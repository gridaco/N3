"""Which object a pixel shows, as a path in the USD scene.

Cycles numbers its objects, but knows nothing of USD, and all copies of one shape share
a number. So a second picture is drawn after the real one: every material then writes
down the number of its object and where that object stands. The place tells the copies
apart, also copies inside copies.
"""

from functools import cached_property
from typing import NamedTuple

import bpy
import numpy as np
from mathutils.kdtree import KDTree

from .nodes import Nodes, is_socket

MOST = 32_767  # numbers that Blender can hold on an object. Copies need none of their own.
DEEPEST = 7  # copies inside copies that Blender draws; those further in are missing without a word


class Shape(NamedTuple):
    """One numbered Blender object."""

    group: "Group"
    path: str  # below the group's root
    place: np.ndarray  # within the group
    kind: str  # matte, shiny, glass or light


class Copies(NamedTuple):
    """One point instancer, or the part of it that repeats one prototype."""

    group: "Group"  # where the instancer itself is
    path: str
    indices: list
    places: np.ndarray


class Group:
    """Shapes that are placed together: the whole scene, or one prototype that copies point at."""

    def __init__(self, collection, origin, root, color=None):
        self.collection = collection
        self.origin = origin  # where a transform that ignores its parents starts from
        self.root = root
        self.color = color  # what an instancer gives to all its copies, for shapes that have no color
        self.used_by = []  # the copies that show this group; none for the scene itself

    def path(self, prim):
        return prim.GetPath().pathString.removeprefix(self.root)

    @cached_property
    def depth(self):
        """How many instancers are around this group, where they are the most. Only right when everything was read."""
        return max((1 + copies.group.depth for copies in self.used_by), default=0)


class Objects:
    def __init__(self):
        self.shapes = []
        self.known = {}  # places of the groups that were asked for, because a scene can hold millions
        # Everything hangs on this. Blender stores a place as move, turn and scale, which cannot hold a skew; the link
        # between a parent and a child can.
        self.anchor = bpy.data.objects.new("anchor", None)
        bpy.context.scene.collection.objects.link(self.anchor)

    def add(self, name, data, place, group):
        made = bpy.data.objects.new(name, data)
        group.collection.objects.link(made)
        made.parent, made.matrix_parent_inverse = self.anchor, place
        return made

    def number(self, made, prim, place, kind, group):
        self.shapes.append(Shape(group, group.path(prim), np.array(place), kind))
        if len(self.shapes) > MOST:
            raise ValueError(f"the scene has more than {MOST} shapes, more than can be told apart")
        made.pass_index = len(self.shapes)

    def places(self, group):
        """Every place where a group is shown, and a function that names the k-th one."""
        if not group.used_by:
            return np.eye(4)[None], lambda k: ""
        if group in self.known:
            return self.known[group]
        parts, names = [], []
        for copies in group.used_by:
            outer, name = self.places(copies.group)
            parts.append(np.einsum("pij,njk->pnik", outer, copies.places).reshape(-1, 4, 4))
            names.append(name)

        def named(k):
            for copies, part, name in zip(group.used_by, parts, names):
                if k < len(part):
                    outer, copy = divmod(k, len(copies.places))
                    return f"{name(outer)}{copies.path}[{copies.indices[copy]}]"
                k -= len(part)
            raise IndexError(k)

        self.known[group] = np.concatenate(parts), named
        return self.known[group]

    def tell(self, numbers, marks):
        """Turn a picture of numbers and marks into a picture of positions in a list of (path, kind).

        0 stands for no object, 1 for the first entry. A mark is what a shape writes down about its place: where its
        origin is and where its X and Y axes point.
        """
        seen = {}  # (path, kind) -> which pixels
        for number in np.unique(numbers[numbers > 0]):
            shape = self.shapes[int(number) - 1]
            pixels = np.flatnonzero(numbers == number)
            places, named = self.places(shape.group)
            if len(places) == 1:
                seen[named(0) + shape.path, shape.kind] = pixels
                continue
            written, back = np.unique(marks.reshape(-1, 9)[pixels], axis=0, return_inverse=True)
            for row, copy in enumerate(nearest(places @ shape.place, written)):
                seen[named(copy) + shape.path, shape.kind] = pixels[back.ravel() == row]
        found = sorted(seen)
        picture = np.zeros(numbers.size, "u4")
        for position, key in enumerate(found, 1):
            picture[seen[key]] = position
        return picture.reshape(numbers.shape), found


def nearest(places, written):
    """For each written mark, the place it came from."""
    wanted = np.concatenate([places[:, :3, 3], places[:, :3, 0], places[:, :3, 1]], 1)
    tree = KDTree(len(wanted))
    for k, origin in enumerate(wanted[:, :3].tolist()):
        tree.insert(origin, k)
    tree.balance()
    found = []
    for mark in written:
        size = 1 + float(np.abs(mark).max())
        _, _, distance = tree.find(mark[:3])
        near = [k for _, k, _ in tree.find_range(mark[:3], distance + 1e-5 * size)]  # copies may share an origin
        errors = np.abs(wanted[near] - mark).max(1)
        if errors.min() > 1e-3 * size:
            raise ValueError("a pixel shows a copy that is not in the scene")
        found.append(near[int(errors.argmin())])
    return found


def write_numbers(surface, distance):
    """Make a material write down which object it is on instead of drawing it.

    Where a surface is more see-through than solid, it writes nothing and lets the next one show.
    """
    nodes = Nodes(surface.material.node_tree)
    solid = nodes.math("GREATER_THAN", surface.solid, 0.4999) if is_socket(surface.solid) else float(surface.solid >= 0.5)
    this = nodes.add("ObjectInfo")
    write(nodes, "number", nodes.math("MULTIPLY", this.outputs["Object Index"], solid), "Value")
    away = nodes.add("CameraData").outputs[distance]
    write(nodes, "distance", nodes.math("MULTIPLY", away, solid), "Value")
    marks = {"origin": this.outputs["Location"]}
    for name, axis in (("axis_x", (1, 0, 0)), ("axis_y", (0, 1, 0))):
        turn = nodes.add("VectorTransform", vector_type="VECTOR", convert_from="OBJECT", convert_to="WORLD")
        nodes.put(axis, turn.inputs[0])
        marks[name] = turn.outputs[0]
    for name, value in marks.items():
        write(nodes, name, nodes.vector("MULTIPLY", value, solid if not is_socket(solid) else nodes.join(solid, solid, solid)), "Color")
    # Anything solid will do. A glowing surface would not: Cycles would list every copy as a light.
    nodes.finish(nodes.blend(solid, nodes.add("BsdfTransparent").outputs[0], nodes.add("BsdfDiffuse").outputs[0]))


def write(nodes, name, value, socket):
    nodes.put(value, nodes.add("OutputAOV", aov_name=name).inputs[socket])


WRITTEN = (("number", "VALUE"), ("distance", "VALUE"), ("origin", "COLOR"), ("axis_x", "COLOR"), ("axis_y", "COLOR"))
