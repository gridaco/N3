"""USD shapes as Blender meshes: points, faces, normals, values on the surface, smoothing."""

import math
from typing import NamedTuple

import bpy
import numpy as np
from pxr import Sdf, UsdGeom, UsdShade

from . import rules

AROUND = 128  # pieces a round shape is cut into, all the way around
PLACES = Sdf.ValueTypeNames
PICTURE_PLACES = (PLACES.TexCoord2fArray, PLACES.TexCoord2hArray, PLACES.TexCoord2dArray, PLACES.Float2Array)
COLORS = (PLACES.Color3fArray, PLACES.Float3Array, PLACES.Color3f, PLACES.Float3)

# How smoothing treats the places of a picture on a surface: USD's words, and Blender's.
PICTURE_SMOOTHING = {
    "none": "SMOOTH_ALL",
    "cornersOnly": "PRESERVE_CORNERS",
    "cornersPlus1": "PRESERVE_CORNERS_AND_JUNCTIONS",
    "cornersPlus2": "PRESERVE_CORNERS_JUNCTIONS_AND_CONCAVE",
    "boundaries": "PRESERVE_BOUNDARIES",
    "all": "NONE",
}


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

    data: bpy.types.Mesh
    scheme: str
    rounds: int  # how often smoothing cuts every face into four
    kind: str  # matte, shiny or glass


def add(scene, prim, place, group):
    surfaces, subsets = surfaces_of(scene, prim)
    key = (original(prim).GetPath(), tuple(s.material.name for s in surfaces), inherited_values(prim))
    solid = UsdGeom.PrimvarsAPI(prim).FindPrimvarWithInheritance("displayOpacity").Get(scene.time)
    if solid and min(solid) < 1 and surfaces[0] is scene.materials.get(None):
        scene.note("See-through shapes without a material are solid.", prim)
    if key not in scene.meshes:
        form = form_of(scene, prim)
        scene.meshes[key] = build(scene, prim, form, surfaces, subsets) if form else None
    mesh = scene.meshes[key]
    if not mesh:
        return
    made = scene.objects.add(prim.GetName(), mesh.data, place, group)
    scene.objects.number(made, prim, place, mesh.kind, group)
    if mesh.rounds:
        smooth = made.modifiers.new("smoothing", "SUBSURF")
        smooth.levels = smooth.render_levels = mesh.rounds
        smooth.subdivision_type = "SIMPLE" if mesh.scheme == "bilinear" else "CATMULL_CLARK"
        smooth.boundary_smooth = "ALL" if scene.value(prim, "interpolateBoundary") == "edgeOnly" else "PRESERVE_CORNERS"
        smooth.uv_smooth = PICTURE_SMOOTHING[scene.value(prim, "faceVaryingLinearInterpolation", "cornersPlus1")]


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
    names = {"BasisCurves": "Curves", "NurbsCurves": "Curves", "HermiteCurves": "Curves", "Points": "Points"}
    scene.note(f"{names.get(kind, f'Shapes of the kind {kind}')} are not drawn.", prim)
    return None


def mesh_form(scene, prim):
    points, counts, corners = (
        np.array(scene.value(prim, name, []), kind)
        for name, kind in (("points", "f4"), ("faceVertexCounts", "i4"), ("faceVertexIndices", "i4"))
    )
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
        self.order = order[form.counts[face] >= 3]
        self.points = form.corners[self.order]
        self.pick = {
            "constant": (1, np.zeros(len(self.order), "i4")),
            "uniform": (len(form.counts), face[self.order]),
            "varying": (len(form.points), self.points),
            "vertex": (len(form.points), self.points),
            "faceVarying": (len(form.corners), self.order),
        }

    def __call__(self, values, interpolation):
        """One value per corner, or nothing when the number of values does not fit."""
        values = np.array(values, "f4")
        wanted, pick = self.pick[interpolation]
        if len(values) < wanted or (interpolation != "constant" and len(values) != wanted):
            return None
        return values.reshape(len(values), -1)[pick]


def build(scene, prim, form, surfaces, subsets):
    spread = Spread(form)
    corners, faces = len(spread.order), len(spread.faces)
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
    if len(holes):  # a hole still shapes how its neighbors are smoothed, so the face stays and is made invisible
        surfaces, subsets = [*surfaces, scene.materials.hole()], [*subsets, holes]
    which = np.zeros(len(form.counts), "i4")
    for position, part in enumerate(subsets, 1):
        which[np.array(part, "i4")] = position
    for surface in surfaces:
        data.materials.append(surface.material)
    data.polygons.foreach_set("material_index", which[spread.faces])
    paint(scene, prim, data, spread, {name: value for s in surfaces for name, value in s.fallbacks.items()})
    crease(scene, prim, data)
    if data.validate():
        scene.note("A shape with broken faces is drawn without them, and without its own normals.", prim)
    elif form.scheme == "none" and form.normals:
        normals = spread(*form.normals)
        if normals is None:
            scene.note("Normals whose number does not fit the shape are left out.", prim)
        else:
            data.normals_split_custom_set(normals)
    # Smoothing gets close enough to its goal with this many faces, and shapes that are already dense need little more.
    rounds = 0 if form.scheme == "none" else max(0, min(5, int(math.log(400_000 / corners, 4))))
    kinds = [s.kind for s in surfaces]
    return Mesh(data, form.scheme, rounds, next(k for k in ("glass", "shiny", "matte") if k in kinds))


def paint(scene, prim, data, spread, fallbacks):
    """Colors and picture places that the shape has or inherits. Materials look them up by name."""
    found = set()
    for own in UsdGeom.PrimvarsAPI(prim).FindPrimvarsWithInheritance():
        name, kind = own.GetPrimvarName(), own.GetTypeName()
        if kind not in PICTURE_PLACES + COLORS or name == "normals" or not own.HasValue():
            continue
        values = own.ComputeFlattened(scene.time)
        if values is not None:
            values = spread(values if kind.isArray else [values], own.GetInterpolation())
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
            color(data, name, np.tile(np.array(value, "f4"), (len(spread.order), 1)))


def color(data, name, values):
    layer = data.color_attributes.new(name, "FLOAT_COLOR", "CORNER")
    layer.data.foreach_set("color", np.concatenate([values, np.ones((len(values), 1), "f4")], 1).ravel())


def crease(scene, prim, data):
    """Edges and points that smoothing leaves sharper. USD goes from 0 to 10; Blender squares its own 0 to 1 to get there."""

    def strength(sharpness):
        return np.sqrt(np.clip(np.array(sharpness, "f4") / 10, 0, 1))

    lengths = np.array(scene.value(prim, "creaseLengths", ()), "i4")
    if len(lengths):
        chain = np.array(scene.value(prim, "creaseIndices"), "i4")
        inside = np.ones(len(chain) - 1, bool)
        inside[np.cumsum(lengths)[:-1] - 1] = False  # from the end of one crease to the start of the next is no edge
        pairs = np.sort(np.stack([chain[:-1], chain[1:]], 1)[inside], 1)
        sharp = np.array(scene.value(prim, "creaseSharpnesses"), "f4")
        sharp = np.repeat(sharp, lengths - 1) if len(sharp) == len(lengths) else sharp  # one per crease, or one per edge
        ends = np.zeros(len(data.edges) * 2, "i4")
        data.edges.foreach_get("vertices", ends)
        edge_of = {tuple(pair): edge for edge, pair in enumerate(np.sort(ends.reshape(-1, 2), 1).tolist())}
        values = np.zeros(len(data.edges), "f4")
        for pair, value in zip(pairs.tolist(), strength(sharp)):
            if tuple(pair) in edge_of:
                values[edge_of[tuple(pair)]] = value
        data.attributes.new("crease_edge", "FLOAT", "EDGE").data.foreach_set("value", values)
    points = np.array(scene.value(prim, "cornerIndices", ()), "i4")
    if len(points):
        values = np.zeros(len(data.vertices), "f4")
        values[points] = strength(scene.value(prim, "cornerSharpnesses"))
        data.attributes.new("crease_vert", "FLOAT", "POINT").data.foreach_set("value", values)
