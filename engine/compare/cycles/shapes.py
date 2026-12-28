"""USD shapes as Blender meshes: points, faces, normals, values on the surface."""

import math
from typing import NamedTuple

import bpy
import numpy as np
from pxr import Sdf, UsdGeom, UsdShade

from . import curves, rules, smoothing

AROUND = 128  # pieces a round shape is cut into, all the way around
PLACES = Sdf.ValueTypeNames
PICTURE_PLACES = (PLACES.TexCoord2fArray, PLACES.TexCoord2hArray, PLACES.TexCoord2dArray, PLACES.Float2Array)
COLORS = (PLACES.Color3fArray, PLACES.Float3Array, PLACES.Color3f, PLACES.Float3)


class Form(NamedTuple):
    """A shape before it becomes a Blender mesh."""

    points: np.ndarray
    counts: np.ndarray  # corners of each face
    corners: np.ndarray  # the point each corner uses
    normals: tuple = None  # (values, how they spread)
    scheme: str = "none"
    left_handed: bool = False


class Mesh(NamedTuple):
    """A finished Blender mesh. Shapes that look the same share one."""

    data: bpy.types.Mesh | bpy.types.Curves
    kind: str  # matte, shiny or glass


def add(scene, prim, place, group):
    surfaces, subsets = surfaces_of(scene, prim)
    key = (original(prim).GetPath(), tuple(s.material.name for s in surfaces), inherited_values(prim), group.color)
    solid = UsdGeom.PrimvarsAPI(prim).FindPrimvarWithInheritance("displayOpacity").Get(scene.time)
    if solid and min(solid) < 1 and surfaces[0] is scene.materials.get(None):
        scene.note("See-through shapes without a material are solid.", prim)
    if key not in scene.meshes:
        if prim.IsA(UsdGeom.BasisCurves):
            data = curves.build(scene, prim, surfaces[0], group.color)
            scene.meshes[key] = Mesh(data, surfaces[0].kind) if data else None
        else:
            form = form_of(scene, prim)
            scene.meshes[key] = build(scene, prim, form, surfaces, subsets, group.color) if form else None
    mesh = scene.meshes[key]
    if not mesh:
        return
    made = scene.objects.add(prim.GetName(), mesh.data, place, group)
    scene.objects.number(made, prim, place, mesh.kind, group)


def original(prim):
    """Native instances show one hidden original each; what is read from it can be shared."""
    return prim.GetPrimInPrototype() if prim.IsInstanceProxy() else prim


def inherited_values(prim):
    """Values that a shape takes from its parents. An instance can bring its own, so they are part of what it looks like."""
    found = UsdGeom.PrimvarsAPI(prim).FindPrimvarsWithInheritance()
    owners = ((p.GetPrimvarName(), original(p.GetAttr().GetPrim()).GetPath()) for p in found)
    return tuple(sorted((name, str(path)) for name, path in owners if path != original(prim).GetPath()))


def surfaces_of(scene, prim):
    """The material of a shape, then those of its parts, with the faces of each part. The final material wins over the preview."""
    subsets = UsdShade.MaterialBindingAPI(prim).GetMaterialBindSubsets()
    bound = [UsdShade.MaterialBindingAPI(p).ComputeBoundMaterial(UsdShade.Tokens.full)[0] for p in (prim, *subsets)]
    return [scene.materials.get(material) for material in bound], [s.GetIndicesAttr().Get(scene.time) or () for s in subsets]


# ---------------------------------------------------------------------- forms


def form_of(scene, prim):
    """The points and faces of a shape, or nothing when there is nothing to draw."""
    kind = prim.GetTypeName()
    if prim.IsA(UsdGeom.Mesh):
        return mesh_form(scene, prim)
    if kind == "Sphere":
        return ball(scene.value(prim, "radius", 1.0))
    if kind == "Cube":
        return box(scene.value(prim, "size", 2.0))
    axis = scene.value(prim, "axis", "Z")
    if kind == "Plane":
        corners = rules.plane(axis, scene.value(prim, "width", 2.0), scene.value(prim, "length", 2.0))
        return Form(np.array(corners, "f4"), np.array([4], "i4"), np.arange(4, dtype="i4"))
    round_kind = kind.removesuffix("_1")
    if round_kind in ("Cylinder", "Cone", "Capsule"):
        if kind.endswith("_1"):
            bottom, top = scene.value(prim, "radiusBottom", 1.0), scene.value(prim, "radiusTop", 1.0)
        else:
            bottom = scene.value(prim, "radius", 1.0)
            top = 0.0 if kind == "Cone" else bottom
        return round_form(round_kind, bottom, top, scene.value(prim, "height", 2.0), axis)
    names = {"NurbsCurves": "Curves", "HermiteCurves": "Curves", "Points": "Points"}
    scene.note(f"{names.get(kind, f'Shapes of the kind {kind}')} are not drawn.", prim)
    return None


def mesh_form(scene, prim):
    # Points that say how fast they move are not on a straight line between two samples.
    points = np.array(UsdGeom.PointBased(prim).ComputePointsAtTime(scene.time, scene.time), "f4")
    counts, corners = (np.array(scene.value(prim, name, []), "i4") for name in ("faceVertexCounts", "faceVertexIndices"))
    if len(points) == 0 or not (counts >= 3).any():
        return None
    if counts.min() < 0 or counts.sum() != len(corners) or corners.min() < 0 or corners.max() >= len(points):
        scene.note("A shape whose faces and points do not fit together is not drawn.", prim)
        return None
    own = UsdGeom.PrimvarsAPI(prim).GetPrimvar("normals")  # wins over the plain attribute
    if own and own.HasValue():
        normals = own.ComputeFlattened(scene.time), own.GetInterpolation()
    else:
        normals = scene.value(prim, "normals"), UsdGeom.Mesh(prim).GetNormalsInterpolation()
    scheme = scene.value(prim, "subdivisionScheme", "catmullClark")
    if scheme == "loop":
        scene.note("Shapes smoothed by the rule for triangles (Loop) are smoothed by the rule for four-sided faces.", prim)
    if scheme == "catmullClark" and scene.value(prim, "triangleSubdivisionRule") == "smooth" and 3 in counts:
        scene.note("Triangles that ask for more smoothing than other faces do not get it.", prim)
    left_handed = scene.value(prim, "orientation") == "leftHanded"
    return Form(points, counts, corners, normals if normals[0] else None, scheme, left_handed)


def ball(radius):
    return revolve([arc(0.0, radius, -math.pi / 2, math.pi / 2)], "Z")


def box(size):
    h = size / 2
    points = [(x, y, z) for x in (-h, h) for y in (-h, h) for z in (-h, h)]
    corners = [0, 1, 3, 2, 4, 6, 7, 5, 0, 4, 5, 1, 2, 3, 7, 6, 0, 2, 6, 4, 1, 5, 7, 3]
    return Form(np.array(points, "f4"), np.full(6, 4, "i4"), np.array(corners, "i4"))


def turned_to(axis, points):
    """A round shape made around Z, turned so that Z becomes its axis."""
    return points[:, {"X": (2, 0, 1), "Y": (1, 2, 0), "Z": (0, 1, 2)}[axis]]


def arc(middle, radius, start, end):
    """Part of a circle in the outline of a round shape, as (distance from the axis, height, and the normal there)."""
    steps = max(1, round(AROUND * abs(end - start) / (2 * math.pi)))
    turns = [start + (end - start) * k / steps for k in range(steps + 1)]
    return [(radius * math.cos(a), middle + radius * math.sin(a), math.cos(a), math.sin(a)) for a in turns]


def round_form(kind, bottom, top, height, axis):
    """Cylinder, cone and capsule, each an outline turned around an axis."""
    low, high = -height / 2, height / 2
    if kind == "Capsule":
        # The radii are where the side meets the round ends. The ends are balls that continue the slope of the side.
        lean = math.atan2(bottom - top, height)
        ends = []
        for sign, radius, edge in ((-1, bottom, low), (1, top, high)):
            ball_radius = radius / math.cos(lean)
            ends.append(arc(edge - ball_radius * math.sin(lean), ball_radius, *sorted((lean, sign * math.pi / 2))))
        return revolve([ends[0] + ends[1]], axis)
    lean = math.atan2(bottom - top, height)
    across, up = math.cos(lean), math.sin(lean)
    outline = [[(0, low, 0, -1), (bottom, low, 0, -1)], [(bottom, low, across, up), (top, high, across, up)]]
    if top > 0:
        outline.append([(top, high, 0, 1), (0, high, 0, 1)])
    return revolve(outline, axis)


def revolve(outline, axis):
    """Turn lines of (distance from the axis, height, normal) around an axis. Lines do not share points, so edges stay sharp."""
    turns = 2 * np.pi * np.arange(AROUND) / AROUND
    points, normals, corners = [], [], []
    for line in outline:
        for j, (distance, height, out, up) in enumerate(line):
            first = len(points) * AROUND
            points.append(np.stack([distance * np.cos(turns), distance * np.sin(turns), np.full(AROUND, height)], 1))
            normals.append(np.stack([out * np.cos(turns), out * np.sin(turns), np.full(AROUND, up)], 1))
            if j:
                here = np.arange(AROUND)
                after = (here + 1) % AROUND
                corners.append(np.stack([here + first - AROUND, after + first - AROUND, after + first, here + first], 1))
    points, normals = (turned_to(axis, np.concatenate(v).astype("f4")) for v in (points, normals))
    corners = np.concatenate(corners).astype("i4")
    return Form(points, np.full(len(corners), 4, "i4"), corners.ravel(), (normals, "vertex"))


# --------------------------------------------------------------------- meshes


class Spread:
    """Brings values that a mesh stores per shape, face, point or corner to every corner that is drawn.

    Faces with fewer than three corners are not drawn, as in USD's own tools, but they still have values in the file.
    """

    def __init__(self, form):
        face = np.repeat(np.arange(len(form.counts)), form.counts)  # of every corner in the file
        order = np.arange(len(face))
        if form.left_handed:  # the front is where the corners run the other way around
            starts = np.cumsum(form.counts) - form.counts
            order = 2 * starts[face] + form.counts[face] - 1 - order
        self.faces = np.flatnonzero(form.counts >= 3)
        counts = form.counts[self.faces]
        self.starts = (np.cumsum(counts) - counts).astype("i4")
        order = order[form.counts[face] >= 3]
        self.points = form.corners[order]
        self.pick = {
            "constant": (1, np.zeros(len(order), "i4")),
            "uniform": (len(form.counts), face[order]),
            "varying": (len(form.points), self.points),
            "vertex": (len(form.points), self.points),
            "faceVarying": (len(form.corners), order),
        }

    def keep(self, corners):
        """Go on with these corners only."""
        self.pick = {word: (wanted, pick[corners]) for word, (wanted, pick) in self.pick.items()}

    def __call__(self, values, interpolation):
        """One value per corner, or nothing when the number of values does not fit."""
        values = np.array(values, "f4")
        wanted, pick = self.pick[interpolation]
        if len(values) < wanted or (interpolation != "constant" and len(values) != wanted):
            return None
        return values.reshape(len(values), -1)[pick]


def build(scene, prim, form, surfaces, subsets, color):
    """`color` is for a shape that brings none of its own."""
    spread = Spread(form)
    corners, faces = len(spread.points), len(spread.faces)
    data = bpy.data.meshes.new(prim.GetName())
    data.vertices.add(len(form.points))
    data.vertices.foreach_set("co", form.points.ravel())
    data.loops.add(corners)
    data.loops.foreach_set("vertex_index", spread.points)
    data.polygons.add(faces)
    data.polygons.foreach_set("loop_start", spread.starts)
    smooth = form.scheme in ("catmullClark", "loop") or (form.scheme == "none" and form.normals is not None)
    data.polygons.foreach_set("use_smooth", np.full(faces, smooth))
    data.update(calc_edges=True)
    holes = scene.value(prim, "holeIndices", ())
    if form.scheme in ("catmullClark", "loop"):
        smoothing.crease(scene, prim, data)
        if scene.value(prim, "interpolateBoundary") == "none":
            holes = [*holes, *spread.faces[smoothing.faces_at_open_edges(data)]]
    if len(holes):  # a hole still shapes how its neighbors are smoothed, so the face stays and is made invisible
        surfaces, subsets = [*surfaces, scene.materials.hole()], [*subsets, holes]
    which = np.zeros(len(form.counts), "i4")
    for position, part in enumerate(subsets, 1):
        which[np.array(part, "i4")] = position
    for surface in surfaces:
        data.materials.append(surface.material)
    data.polygons.foreach_set("material_index", which[spread.faces])
    smoothing.mark(data, "CORNER", np.arange(corners, dtype="i4"))
    broken = data.validate()
    left = smoothing.take_marks(data)
    if broken:
        scene.note("A shape with broken faces is drawn without them, and without its own normals.", prim)
        spread.keep(left)
    if form.scheme != "none":
        rounds = rules.rounds_of_smoothing(corners)
        if rounds:
            spread = smoothing.Smooth(scene, prim, data, spread, form.scheme, rounds)
            data = spread.mesh
        else:
            scene.note("Shapes with more than a million corners are not smoothed.", prim)
    elif form.normals and not broken:
        normals = spread(*form.normals)
        if normals is None:
            scene.note("Normals whose number does not fit the shape are left out.", prim)
        else:
            data.normals_split_custom_set(normals)
    fallbacks = {name: value for s in surfaces for name, value in s.fallbacks.items()}
    paint(scene, prim, data, spread, fallbacks | ({"displayColor": color} if color else {}))
    kinds = [s.kind for s in surfaces]
    return Mesh(data, next(k for k in ("glass", "shiny", "matte") if k in kinds))


def paint(scene, prim, data, spread, fallbacks):
    """Colors and picture places that the shape has or inherits. Materials look them up by name."""
    found = set()
    for own in UsdGeom.PrimvarsAPI(prim).FindPrimvarsWithInheritance():
        name, kind = own.GetPrimvarName(), own.GetTypeName()
        if kind not in PICTURE_PLACES + COLORS or name == "normals" or not own.HasValue():
            continue
        values = own.ComputeFlattened(scene.time)
        if values is not None:
            values = values if kind.isArray else [values]
            if kind.role == Sdf.ValueRoleNames.Color:
                values = scene.linear(own.GetAttr(), values)
            values = spread(values, own.GetInterpolation())
        if values is None:
            scene.note("Colors or picture places whose number does not fit the shape are left out.", prim)
            continue
        found.add(name)
        if kind in PICTURE_PLACES:
            layer = data.uv_layers.new(name=name, do_init=False)
            if layer:
                layer.uv.foreach_set("vector", values.ravel())
            else:
                scene.note("Blender holds at most eight sets of picture places; the rest is left out.", prim)
        else:
            color(data, name, values)
    for name, value in fallbacks.items():  # what a material falls back to when the shape brings nothing
        if name not in found:
            color(data, name, spread([value], "constant"))


def color(data, name, values):
    layer = data.color_attributes.new(name, "FLOAT_COLOR", "CORNER")
    layer.data.foreach_set("color", np.concatenate([values, np.ones((len(values), 1), "f4")], 1).ravel())
