"""The smooth surface that a cage stands for. Most meshes in USD are cages."""

import bpy
import numpy as np

from . import rules

INFINITE = 10  # as sharp as it gets in USD: the surface has a fold there

# How smoothing treats values that belong to the corners of faces: USD's words, and Blender's.
BY_CORNER = {
    "none": "SMOOTH_ALL",
    "cornersOnly": "PRESERVE_CORNERS",
    "cornersPlus1": "PRESERVE_CORNERS_AND_JUNCTIONS",
    "cornersPlus2": "PRESERVE_CORNERS_JUNCTIONS_AND_CONCAVE",
    "boundaries": "PRESERVE_BOUNDARIES",
    "all": "NONE",
}


class Smooth:
    """Cuts the faces of a cage into small ones on the surface, and brings values to the corners of those.

    Blender smooths points by one rule and values by corner by another, like USD. Values by point it only blends straight
    over a face, but in USD they go the way of the points. So here they go through Blender as if they were points.
    """

    def __init__(self, scene, prim, cage, spread, scheme, rounds):
        self.cage, self.spread, self.rounds = cage, spread, rounds
        self.kind = "SIMPLE" if scheme == "bilinear" else "CATMULL_CLARK"
        self.boundary = "ALL" if scene.value(prim, "interpolateBoundary") == "edgeOnly" else "PRESERVE_CORNERS"
        self.by_corner = BY_CORNER[scene.value(prim, "faceVaryingLinearInterpolation", "cornersPlus1")]
        mark(cage, "FACE", read(cage.polygons, "loop_start", "i4"))
        self.mesh = self.finer(cage, self.kind)
        # For every corner of a small face the first corner of the face it was cut from.
        self.same_face = np.repeat(take_marks(self.mesh), 4)
        self.points = read(self.mesh.loops, "vertex_index", "i4")

    def __call__(self, values, interpolation):
        """One value per corner, or nothing when the number of values does not fit."""
        at_corners = self.spread(values, interpolation)
        if at_corners is None:
            return None
        if interpolation in ("constant", "uniform"):
            return at_corners[self.same_face]
        cage = self.cage.copy()
        width = at_corners.shape[1]
        if interpolation == "faceVarying":
            pairs = [f"values {start}" for start in range(0, width, 2)]
            for start, name in enumerate(pairs):
                pair = at_corners[:, [2 * start, min(2 * start + 1, width - 1)]]
                cage.attributes.new(name, "FLOAT2", "CORNER").data.foreach_set("vector", pair.ravel())
            mesh = self.finer(cage, self.kind)
            found = np.concatenate([read(mesh.attributes[name].data, "vector", "f4", 2) for name in pairs], 1)
        else:
            points = np.zeros((len(cage.vertices), 3), "f4")
            points[:, :width] = np.array(values, "f4").reshape(-1, width)
            cage.vertices.foreach_set("co", points.ravel())
            mesh = self.finer(cage, "SIMPLE" if interpolation == "varying" else self.kind)
            found = read(mesh.vertices, "co", "f4", 3)[self.points]
        bpy.data.meshes.remove(mesh)
        bpy.data.meshes.remove(cage)
        return found[:, :width]

    def finer(self, cage, kind):
        # In a scene of its own, because Blender looks through all of a scene each time.
        aside = bpy.data.scenes.new("smoothing")
        holder = bpy.data.objects.new("smoothing", cage)
        aside.collection.objects.link(holder)
        smooth = holder.modifiers.new("smoothing", "SUBSURF")
        smooth.levels = smooth.render_levels = self.rounds
        smooth.subdivision_type, smooth.boundary_smooth, smooth.uv_smooth = kind, self.boundary, self.by_corner
        with bpy.context.temp_override(scene=aside, view_layer=aside.view_layers[0]):
            graph = bpy.context.evaluated_depsgraph_get()
            made = bpy.data.meshes.new_from_object(holder.evaluated_get(graph), preserve_all_data_layers=True, depsgraph=graph)
        bpy.data.objects.remove(holder)
        bpy.data.scenes.remove(aside)
        return made


def read(items, name, kind, width=1):
    """All numbers that Blender has under a name."""
    found = np.empty(len(items) * width, kind)
    items.foreach_get(name, found)
    return found.reshape(-1, width) if width > 1 else found


def mark(mesh, domain, numbers):
    """Put numbers on a mesh that tell later where its parts come from, because Blender takes them along."""
    mesh.attributes.new("mark", "INT", domain).data.foreach_set("value", numbers)


def take_marks(mesh):
    marks = mesh.attributes["mark"]
    numbers = read(marks.data, "value", "i4")
    mesh.attributes.remove(marks)
    return numbers


def crease(scene, prim, cage):
    """Edges and points that smoothing leaves sharper. USD goes from 0 to 10; Blender squares its own 0 to 1 to get there."""

    def strength(sharpness):
        return np.sqrt(np.clip(np.array(sharpness, "f4") / INFINITE, 0, 1))

    lengths = np.array(scene.value(prim, "creaseLengths", ()), "i4")
    if len(lengths):
        chain = np.array(scene.value(prim, "creaseIndices"), "i4")
        inside = np.ones(len(chain) - 1, bool)
        inside[np.cumsum(lengths)[:-1] - 1] = False  # from the end of one crease to the start of the next is no edge
        pairs = np.sort(np.stack([chain[:-1], chain[1:]], 1)[inside], 1)
        sharp = np.array(scene.value(prim, "creaseSharpnesses"), "f4")
        sharp = np.repeat(sharp, lengths - 1) if len(sharp) == len(lengths) else sharp  # one per crease, or one per edge
        ends = np.sort(read(cage.edges, "vertices", "i4", 2), 1)
        edge_of = {tuple(pair): edge for edge, pair in enumerate(ends.tolist())}
        values = np.zeros(len(cage.edges), "f4")
        for pair, value in zip(pairs.tolist(), strength(sharp)):
            if tuple(pair) in edge_of:
                values[edge_of[tuple(pair)]] = value
        cage.attributes.new("crease_edge", "FLOAT", "EDGE").data.foreach_set("value", values)
        # Without this, Blender would round the light over the fold.
        cage.attributes.new("sharp_edge", "BOOLEAN", "EDGE").data.foreach_set("value", values >= 1)
    points = np.array(scene.value(prim, "cornerIndices", ()), "i4")
    if len(points):
        values = np.zeros(len(cage.vertices), "f4")
        values[points] = strength(scene.value(prim, "cornerSharpnesses"))
        cage.attributes.new("crease_vert", "FLOAT", "POINT").data.foreach_set("value", values)


def faces_at_open_edges(cage):
    """The faces that USD's "none" leaves out: those with a point where the cage ends, unless it ends in a fold."""
    uses = np.bincount(read(cage.loops, "edge_index", "i4"), minlength=len(cage.edges))
    creases = cage.attributes.get("crease_edge")
    folds = read(creases.data, "value", "f4") >= 1 if creases else np.zeros(len(cage.edges), bool)
    ends = read(cage.edges, "vertices", "i4", 2)[(uses == 1) & ~folds]
    touched = np.isin(read(cage.loops, "vertex_index", "i4"), ends)
    return np.flatnonzero(np.logical_or.reduceat(touched, read(cage.polygons, "loop_start", "i4")))
