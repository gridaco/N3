"""List what is in USD files, read with nothing but OpenUSD's own Python classes.

    Blender -b --factory-startup --disable-autoexec --python-exit-code 1 -t 1 \\
        -P engine/hydra/proof/list_usd.py -- FOLDER FILE...

This is the second opinion on `examples/list.rs`. It prints the same columns, but asks UsdGeom
and UsdLux directly instead of Hydra, and shares no code with the crate. Blender only lends
its Python, which brings these classes and numpy; nothing is loaded into Blender itself.

Writes one text file into FOLDER for every scene and frame. `compare.py` starts this and says
where the two lists differ.
"""

from pathlib import Path
import sys

import numpy as np
from pxr import Gf, Usd, UsdGeom, UsdLux, UsdRender, UsdShade


# A prototype may be a mere class or override, which is not part of the scene by itself.
IN_SCENE = Usd.TraverseInstanceProxies(Usd.PrimDefaultPredicate)
IN_PROTOTYPE = Usd.TraverseInstanceProxies(Usd.PrimIsActive & Usd.PrimIsLoaded)

SHOWN, NOT_SHOWN = ("default", "render"), ("proxy", "guide")  # purposes
SOLIDS = ("Sphere", "Cube", "Cylinder", "Cylinder_1", "Cone", "Capsule", "Capsule_1", "Plane")
LINEAR = Gf.ColorSpace("lin_rec709_scene")


class Group:
    """Things that are placed together: the whole scene, or one prototype with all its copies."""

    def __init__(self, root, names, places, colors, outer, key):
        self.root = root
        self.names = names  # one for each copy, to put in front of the path inside
        self.places = places  # from the root to the world in meters with Y up, for row vectors
        self.colors = colors  # what each copy hands down to shapes without a color, or None
        self.outer = outer  # the group the instancer is in
        self.key = key  # tells apart two uses of the same prototype

    def inside(self, path):
        return path.pathString.removeprefix(self.root.GetPath().pathString.rstrip("/"))


class Reader:
    def __init__(self, stage, time, out):
        self.stage, self.time, self.out = stage, time, out
        self.meters = UsdGeom.GetStageMetersPerUnit(stage)
        self.transforms = UsdGeom.XformCache(time)
        self.copies = {}  # lists of an instancer by its path; several native instances share them
        self.said = set()  # what is already in the list of missing things

    def read(self):
        to_ours = np.eye(4)
        if UsdGeom.GetStageUpAxis(self.stage) == UsdGeom.Tokens.z:
            to_ours[:3, :3] = [[1, 0, 0], [0, 0, -1], [0, 1, 0]]
        to_ours[:3, :3] *= self.meters
        whole = Group(self.stage.GetPseudoRoot(), [""], to_ours[None], None, None, "")
        for child in whole.root.GetFilteredChildren(IN_SCENE):
            self.visit(child, whole, True)
        self.picture()
        for error in self.stage.GetCompositionErrors():
            self.line("missing", "", str(error.rootSite.path), "a part of the file")

    def line(self, *columns):
        self.out.write("\t".join(columns) + "\n")

    # ------------------------------------------------------------- walking through the scene

    def visit(self, prim, group, visible):
        """Reads a prim and everything under it. Who hides something also hides what is inside."""
        thing = UsdGeom.Imageable(prim)
        if thing and thing.GetVisibilityAttr().Get(self.time) == UsdGeom.Tokens.invisible:
            visible = False
        if prim.IsA(UsdGeom.PointInstancer):
            if visible:
                self.instancer(prim, group)
            return  # what is below only shows through the copies
        if prim.IsA(UsdGeom.Camera):
            self.camera(prim, group)  # takes pictures even when it is hidden itself
        elif visible and thing and thing.ComputePurpose() not in NOT_SHOWN:
            if thing.ComputePurpose() not in SHOWN:
                if prim.HasAPI(UsdLux.LightAPI) or prim.IsA(UsdGeom.Gprim):
                    self.missing(prim, group, "an unknown purpose")
            elif prim.IsA(UsdGeom.Gprim):
                self.shape(prim, group)
            elif prim.HasAPI(UsdLux.LightAPI):
                self.light(prim, group)
        for child in prim.GetFilteredChildren(IN_PROTOTYPE if group.outer else IN_SCENE):
            self.visit(child, group, visible)

    def instancer(self, prim, group):
        original = prim.GetPrimInPrototype() if prim.IsInstanceProxy() else prim
        if original.GetPath() not in self.copies:
            instancer = UsdGeom.PointInstancer(prim)
            matrices = instancer.ComputeInstanceTransformsAtTime(
                self.time, self.time, UsdGeom.PointInstancer.IncludeProtoXform, UsdGeom.PointInstancer.IgnoreMask
            )
            shown = instancer.ComputeMaskAtTime(self.time)
            which = np.array(instancer.GetProtoIndicesAttr().Get(self.time) or [], "i8")
            matrices = np.array(matrices, "f8").reshape(-1, 4, 4)
            shown = np.array(shown, bool) if len(shown) else np.ones(len(which), bool)
            self.copies[original.GetPath()] = matrices, shown, which
        matrices, shown, which = self.copies[original.GetPath()]
        own = self.place(prim, group)
        colors = self.colors_of_copies(prim, group, len(which))
        for position, path in enumerate(UsdGeom.PointInstancer(prim).GetPrototypesRel().GetForwardedTargets()):
            copies = np.flatnonzero((which == position) & shown)
            if not len(copies):
                continue
            path_here = group.inside(prim.GetPath())
            inside = Group(
                self.stage.GetPrimAtPath(path),
                [f"{name}{path_here}[{copy}]" for name in group.names for copy in copies],
                (matrices[copies][None] @ own[:, None]).reshape(-1, 4, 4),
                None if colors is None else colors[:, copies].reshape(-1, 3),
                group,
                f"{self.name(prim, group)[0]}[{position}]",
            )
            self.visit(inside.root, inside, True)

    def colors_of_copies(self, prim, group, count):
        """One for each place of the instancer and each of its copies."""
        primvar = self.closest(prim, group)
        if primvar:
            # As if the instancer were a cloud of points: every copy gets one value, or all get the same.
            for_all = primvar.GetInterpolation() in (UsdGeom.Tokens.constant, UsdGeom.Tokens.uniform)
            colors = self.linear(primvar)
            if len(colors) == (1 if for_all else count):
                return np.repeat(np.broadcast_to(colors, (count, 3))[None], len(group.names), 0)
            self.missing(prim, group, "colors that do not fit")
        return None if group.colors is None else np.repeat(group.colors[:, None], count, 1)

    # --------------------------------------------------------------------- where things are

    def place(self, prim, group):
        """From a prim to our world, once for each copy."""
        if not group.outer:
            own = self.transforms.GetLocalToWorldTransform(prim)
        else:
            own, ignores_parents = self.transforms.ComputeRelativeTransform(prim, group.root)
            assert not ignores_parents, f"{prim.GetPath()} ignores its parents inside a copy, which has no written rule"
        return np.array(own) @ group.places

    def name(self, prim, group):
        """What all copies of a thing have in common, and the path of the first copy."""
        while not prim.GetPath().HasPrefix(group.root.GetPath()):
            group = group.outer  # a material can live outside of the prototype that uses it
        original = prim.GetPrimInPrototype() if prim.IsInstanceProxy() else prim
        return f"{group.key}{original.GetPath()}", group.names[0] + group.inside(prim.GetPath())

    def missing(self, prim, group, what):
        columns = (*self.name(prim, group), what)
        if columns not in self.said:
            self.said.add(columns)
            self.line("missing", *columns)

    # ------------------------------------------------------------------------------- shapes

    def shape(self, prim, group):
        if prim.IsA(UsdGeom.Mesh):
            facts = self.mesh(prim, group)
        elif prim.GetTypeName() in SOLIDS:
            facts = self.solid(prim, group)
        else:
            return self.missing(prim, group, prim.GetTypeName())
        if not facts:
            return None
        triangles, reach, area, volume, normals, colors = facts
        if prim.HasAPI(UsdLux.LightAPI):
            self.missing(prim, group, "its light")

        material = UsdShade.MaterialBindingAPI(prim).ComputeBoundMaterial(UsdShade.Tokens.full)[0]
        if material:
            self.missing(material.GetPrim(), group, "a material")
        for part in UsdGeom.Subset.GetAllGeomSubsets(UsdGeom.Imageable(prim)):
            own = UsdShade.MaterialBindingAPI(part.GetPrim()).ComputeBoundMaterial(UsdShade.Tokens.full)[0]
            if own.GetPath() != material.GetPath():
                self.missing(part.GetPrim(), group, "a material for some faces")

        places = self.place(prim, group)
        low, high = -reach(-places[:, :3, :3]) + places[:, 3, :3], reach(places[:, :3, :3]) + places[:, 3, :3]
        mirrored = np.linalg.det(places[:, :3, :3]) < 0
        path = group.inside(prim.GetPath())
        for copy, name in enumerate(group.names):
            if not places[copy, :3, :3].any():
                continue  # shrunk to a point, so there is nothing to see
            color = colors
            if color == "-" and group.colors is not None:
                color = f"all {numbers(group.colors[copy])}"
            self.line(
                "object",
                name + path,
                str(triangles),
                numbers(low[copy]),
                numbers(high[copy]),
                str(bool(mirrored[copy])).lower(),
                number(area),
                number(volume),
                normals,
                color,
                self.name(material.GetPrim(), group)[0] if material else "-",
            )

    def mesh(self, prim, group):
        mesh = UsdGeom.Mesh(prim)
        points = np.array(mesh.GetPointsAttr().Get(self.time) or [], "f4").reshape(-1, 3)
        counts = np.array(mesh.GetFaceVertexCountsAttr().Get(self.time) or [], "i8")
        corners = np.array(mesh.GetFaceVertexIndicesAttr().Get(self.time) or [], "i8")
        fits = counts.sum() == len(corners) and (counts >= 0).all() and ((corners >= 0) & (corners < len(points))).all()
        if not fits:
            return self.missing(prim, group, "a mesh that contradicts itself")
        faces = Faces(points.astype("f8"), counts, corners, mesh.GetHoleIndicesAttr().Get(self.time) or [])
        if not len(faces.used):
            return None

        normals = "-"
        if mesh.GetSubdivisionSchemeAttr().Get(self.time) == UsdGeom.Tokens.none:
            primvar = UsdGeom.PrimvarsAPI(prim).GetPrimvar("normals")  # wins over the plain attribute
            if primvar and primvar.HasValue():
                values, spread = primvar.ComputeFlattened(self.time), primvar.GetInterpolation()
            else:
                values, spread = mesh.GetNormalsAttr().Get(self.time), mesh.GetNormalsInterpolation()
            if values:
                values = np.array(values, "f4")
                lengths = np.linalg.norm(values, axis=1, keepdims=True)
                normals = faces.summary(np.divide(values, lengths, np.zeros_like(values), where=lengths > 0), spread)
        else:
            self.missing(prim, group, "smoothing")
        if normals is None:
            normals = self.missing(prim, group, "normals that do not fit") or "-"

        colors, primvar = "-", self.closest(prim, group)
        if primvar:
            colors = faces.summary(self.linear(primvar), primvar.GetInterpolation())
        if colors is None:
            colors = self.missing(prim, group, "colors that do not fit") or "-"

        volume = faces.volume
        if mesh.GetOrientationAttr().Get(self.time) == UsdGeom.Tokens.leftHanded:
            volume = -volume
        return faces.triangles, faces.reach, faces.area, volume, normals, colors

    def solid(self, prim, group):
        def value(name):
            return prim.GetAttribute(name).Get(self.time)

        kind = prim.GetTypeName()
        axis = "XYZ".index(value("axis")) if prim.HasAttribute("axis") else 2
        if kind == "Sphere":
            facts = ball(value("radius"))
        elif kind == "Cube":
            facts = cube(value("size"))
        elif kind == "Plane":
            facts = plane(value("width"), value("length"), axis)
        elif kind == "Cylinder":
            facts = cylinder(value("radius"), value("radius"), value("height"), axis)
        elif kind == "Cylinder_1":
            facts = cylinder(value("radiusBottom"), value("radiusTop"), value("height"), axis)
        elif kind == "Cone":
            facts = cylinder(value("radius"), 0.0, value("height"), axis)
        elif kind == "Capsule":
            facts = capsule(value("radius"), value("radius"), value("height"), axis)
        else:
            facts = capsule(value("radiusBottom"), value("radiusTop"), value("height"), axis)
        if not facts[1]:
            return None  # without an area there is nothing to see
        colors, primvar = "-", self.closest(prim, group)
        if primvar and primvar.GetInterpolation() != UsdGeom.Tokens.constant:
            self.missing(prim, group, "colors along a solid")
        elif primvar:
            values = self.linear(primvar)
            if len(values) == 1:
                colors = f"all {numbers(values[0])}"
            else:
                self.missing(prim, group, "colors that do not fit")
        return kind, *facts, "-", colors

    # ------------------------------------------------------------------------------- colors

    def closest(self, prim, group):
        """The color a prim has itself or gets from its parents, up to the root of its group."""
        found = UsdGeom.PrimvarsAPI(prim).FindPrimvarWithInheritance("displayColor")
        if found and found.HasValue() and found.GetAttr().GetPath().HasPrefix(group.root.GetPath()):
            return found
        return None

    def linear(self, primvar):
        """The values of a color primvar, without its index list, in linear Rec. 709."""
        colors = primvar.ComputeFlattened(self.time)
        colors = np.array(colors if primvar.GetTypeName().isArray else [colors], "f4")
        return self.converted(colors, primvar.GetAttr())

    def converted(self, colors, attribute):
        space = Usd.ColorSpaceAPI.ComputeColorSpaceName(attribute, None)
        if not space or space == LINEAR.GetName():
            return colors
        source = Gf.ColorSpace(space)
        return np.array([LINEAR.Convert(source, Gf.Vec3f(*color.tolist())).GetRGB() for color in colors], "f4")

    # ------------------------------------------------------------------ lights, cameras, picture

    def light(self, prim, group):
        def value(name, otherwise):
            attribute = prim.GetAttribute(name)
            found = attribute.Get(self.time) if attribute else None
            return otherwise if found is None else found

        kind = prim.GetTypeName()
        if kind not in ("RectLight", "DomeLight", "DomeLight_1"):
            return self.missing(prim, group, kind)
        light = UsdLux.LightAPI(prim)
        color = np.array([light.GetColorAttr().Get(self.time)], "f4")
        radiance = self.converted(color, light.GetColorAttr())[0] * value("inputs:intensity", 1.0)
        radiance = radiance * 2.0 ** value("inputs:exposure", 0.0)
        if value("inputs:enableColorTemperature", False):
            radiance = radiance * np.array(UsdLux.BlackbodyTemperatureAsRgb(value("inputs:colorTemperature", 6500.0)))

        asks_for = {
            "a picture": bool(getattr(value("inputs:texture:file", None), "path", "")),
            "a light profile": bool(getattr(value("inputs:shaping:ies:file", None), "path", "")),
            "a cone": value("inputs:shaping:cone:angle", 90.0) < 90
            or value("inputs:shaping:cone:softness", 0.0) > 0
            or value("inputs:shaping:focus", 0.0) != 0,
            "other reflections": value("inputs:diffuse", 1.0) != 1 or value("inputs:specular", 1.0) != 1,
            "no shadows": not value("inputs:shadow:enable", True),
            "other shadows": any(value("inputs:shadow:color", (0, 0, 0))) or value("inputs:shadow:distance", -1.0) >= 0,
            "only some objects": not (
                self.is_for_all(light.GetLightLinkCollectionAPI()) and self.is_for_all(light.GetShadowLinkCollectionAPI())
            ),
            "filters": bool(light.GetFiltersRel().GetForwardedTargets()),
            "portals": kind != "RectLight" and bool(prim.GetRelationship("portals").GetForwardedTargets()),
        }
        for what in (what for what, asked in asks_for.items() if asked):
            self.missing(prim, group, what)

        for name, place in zip(group.names, self.place(prim, group)):
            name += group.inside(prim.GetPath())
            if kind == "RectLight":
                right, up, back = place[:3, :3]
                right, up = right * value("inputs:width", 1.0), up * value("inputs:height", 1.0)
                if np.linalg.det(place[:3, :3]) < 0:
                    right = -right  # the same rectangle, described so that it still shines along its -Z
                one = radiance
                if value("inputs:normalize", False):
                    one = radiance / (np.linalg.norm(np.cross(right, up)) / self.meters**2)
                self.line("rectangle", name, numbers(place[3, :3]), numbers(right), numbers(up), numbers(one), "true")
            else:
                turn = place[:3, :3]
                pole = value("poleAxis", "scene") if kind == "DomeLight_1" else "Y"
                if pole == "Z" or (pole == "scene" and UsdGeom.GetStageUpAxis(self.stage) == UsdGeom.Tokens.z):
                    turn = np.array([[1, 0, 0], [0, 0, 1], [0, -1, 0]]) @ turn  # brings the picture's top, +Y, to +Z
                right, top = (axis / np.linalg.norm(axis) for axis in turn[:2])
                self.line("dome", name, numbers(right), numbers(top), numbers(radiance), "true")
        return None

    def is_for_all(self, collection):
        rules = collection.ComputeMembershipQuery().GetAsPathExpansionRuleMap()
        return {str(path): str(rule) for path, rule in rules.items()} == {"/": "expandPrims"}

    def camera(self, prim, group):
        camera = UsdGeom.Camera(prim)
        lens = camera.GetCamera(self.time)
        if lens.fStop > 0:
            self.missing(prim, group, "focus")
        if camera.GetShutterCloseAttr().Get(self.time) > camera.GetShutterOpenAttr().Get(self.time):
            self.missing(prim, group, "motion blur")
        if lens.clippingPlanes:
            self.missing(prim, group, "clipping planes")
        window, clip = lens.frustum.window, lens.clippingRange
        flat = lens.projection == Gf.Camera.Orthographic
        for name, place in zip(group.names, self.place(prim, group)):
            back = place[2, :3] / np.linalg.norm(place[2, :3])
            up = place[1, :3] - place[1, :3] @ back * back
            up /= np.linalg.norm(up)
            axes = np.array([np.cross(up, back), up, -back])
            # USD takes the world to the camera by the inverse of its whole transform, so its
            # size counts too. Here two corners of the picture go the other way, to the world.
            low, high = (axes @ (np.array([*corner, -1.0]) @ place[:3, :3]) for corner in (window.min, window.max))
            deep = np.linalg.norm(place[2, :3])
            self.line(
                "camera",
                name + group.inside(prim.GetPath()),
                numbers(place[3, :3]),
                numbers(axes[0]),
                numbers(axes[1]),
                "orthographic" if flat else "perspective",
                numbers(low[:2] if flat else low[:2] / low[2]),
                numbers(high[:2] if flat else high[:2] / high[2]),
                number(clip.min * deep),
                number(clip.max * deep),
                number(camera.ComputeLinearExposureScale(self.time)),
            )

    def picture(self):
        settings = UsdRender.Settings.GetStageRenderSettings(self.stage)
        if not settings:
            return
        path = str(settings.GetPath())
        cameras = settings.GetCameraRel().GetForwardedTargets()
        found = cameras and bool(UsdGeom.Camera.Get(self.stage, cameras[0]))
        size = settings.GetResolutionAttr().Get(self.time)
        self.line("picture", path, str(cameras[0]) if found else "-", str(size[0]), str(size[1]))
        asks_for = {
            "a camera that is not there": not found,
            "another fit": settings.GetAspectRatioConformPolicyAttr().Get(self.time) != "expandAperture",
            "other pixels": settings.GetPixelAspectRatioAttr().Get(self.time) != 1,
            "a part of the picture": settings.GetDataWindowNDCAttr().Get(self.time) != Gf.Vec4f(0, 0, 1, 1),
            "products": bool(settings.GetProductsRel().GetForwardedTargets()),
            "other purposes": list(settings.GetIncludedPurposesAttr().Get(self.time)) != ["default", "render"],
            "other materials": list(settings.GetMaterialBindingPurposesAttr().Get(self.time)) != ["full", ""],
            "another color space": settings.GetRenderingColorSpaceAttr().Get(self.time) not in (None, "", LINEAR.GetName()),
        }
        for what in (what for what, asked in asks_for.items() if asked):
            self.line("missing", path, path, what)


# ------------------------------------------------------------------------------------ meshes


class Faces:
    """Measures a mesh without cutting anything but quads, whose cut has a rule."""

    def __init__(self, points, counts, corners, holes):
        self.sizes = {"constant": 1, "uniform": len(counts), "varying": len(points), "vertex": len(points)}
        self.sizes["faceVarying"] = len(corners)
        keep = counts >= 3
        keep[np.array(holes, "i8")] = False
        starts = np.cumsum(counts) - counts
        self.triangles, self.area, self.volume = int((counts[keep] - 2).sum()), 0.0, 0.0
        places, faces = [], []
        self.reached = points[np.unique(corners[np.repeat(keep, counts)])]
        if not len(self.reached):
            self.used = []
            return
        low, high = self.reached.min(0), self.reached.max(0)
        middle = (low + high) / 2
        self.seen_from_middle = (points - middle) / (high - middle).max()  # at most one away
        for size in np.unique(counts[keep]):
            these = np.flatnonzero(keep & (counts == size))
            where = starts[these][:, None] + np.arange(size)
            self.measure(points[corners[where]] - middle, size)
            places.append(where.ravel())
            faces.append(np.repeat(these, size))
        self.places, self.faces = np.concatenate(places), np.concatenate(faces)
        self.used = corners[self.places]

    def measure(self, polygons, size):
        def across(a, b, c):
            return np.cross(polygons[:, b] - polygons[:, a], polygons[:, c] - polygons[:, a])

        fan = np.stack([across(0, k, k + 1) for k in range(1, size - 1)])
        if size == 4:
            # The first diagonal, unless the halves then face opposite ways.
            other = (fan[0] * fan[1]).sum(1) < 0
            fan[0][other], fan[1][other] = across(0, 1, 3)[other], across(1, 2, 3)[other]
            self.area += np.linalg.norm(fan, axis=2).sum() / 2
            anchors = np.where(other[:, None], polygons[:, 1], polygons[:, 0])
            self.volume += (fan[0] * polygons[:, 0]).sum() / 6 + (fan[1] * anchors).sum() / 6
        else:
            # What lies outside of a concave polygon is counted once in each direction, so it cancels.
            self.area += np.linalg.norm(fan.sum(0), axis=1).sum() / 2
            self.volume += (fan.sum(0) * polygons[:, 0]).sum() / 6

    def reach(self, directions):
        """How far the points go along the columns of some matrices."""
        step = max(1, 2_000_000 // len(self.reached))
        parts = [directions[at : at + step] for at in range(0, len(directions), step)]
        return np.concatenate([(self.reached @ part).max(1) for part in parts])

    def summary(self, values, spread):
        """Sums up which values belong to which points. Nothing when their number does not fit."""
        if len(values) != self.sizes[spread]:
            return None
        if spread == "constant":
            return f"all {numbers(values[0])}"
        pick = {"uniform": self.faces, "varying": self.used, "vertex": self.used, "faceVarying": self.places}[spread]
        bits = np.ascontiguousarray(values[pick], "f4").view("i4")
        pairs = np.unique(np.column_stack([self.used.astype("i4"), bits]), axis=0)
        values = np.ascontiguousarray(pairs[:, 1:]).view("f4").astype("f8")
        twist = np.cross(self.seen_from_middle[pairs[:, 0]], values)
        return f"{len(pairs)} {numbers(values.sum(0))} {numbers(twist.sum(0))}"


# ------------------------------------------------------------------------------------ solids
#
# Exact, not made of triangles. Each gives how far it goes along the columns of some matrices,
# its area and its volume.


def ball(radius):
    return lambda d: radius * length(d), 4 * np.pi * radius**2, 4 / 3 * np.pi * radius**3


def cube(size):
    return lambda d: size / 2 * np.abs(d).sum(1), 6 * size**2, size**3


def plane(width, length, axis):
    """Width runs along X, but along Z when that is the axis. Length runs along Y, but along Z when Y is the axis."""
    w, h = {0: (2, 1), 1: (0, 2), 2: (0, 1)}[axis]
    return lambda d: np.abs(d[:, w]) * width / 2 + np.abs(d[:, h]) * length / 2, width * length, 0.0


def cylinder(bottom, top, height, axis):
    def reach(d):
        along, across = d[:, axis], length(np.delete(d, axis, 1))
        return np.maximum(height / 2 * along + top * across, -height / 2 * along + bottom * across)

    side = np.pi * (bottom + top) * np.hypot(height, bottom - top)
    volume = np.pi * height / 3 * (bottom**2 + bottom * top + top**2)
    return reach, side + np.pi * (bottom**2 + top**2), volume


def capsule(bottom, top, height, axis):
    """A cylinder whose ends are parts of balls that go on smoothly from its side."""
    slope = (bottom - top) / height if height else 0.0
    balls = [(r * np.hypot(1, slope), z - r * slope) for r, z in ((bottom, -height / 2), (top, height / 2))]

    def reach(d):
        return np.maximum(*(middle * d[:, axis] + radius * length(d) for radius, middle in balls))

    _, area, volume = cylinder(bottom, top, height, axis)
    area -= np.pi * (bottom**2 + top**2)
    lean = slope / np.hypot(1, slope)
    for (radius, _), high in zip(balls, (radius_part * (1 + sign * lean) for (radius_part, _), sign in zip(balls, (1, -1)))):
        area += 2 * np.pi * radius * high
        volume += np.pi * high**2 * (3 * radius - high) / 3
    return reach, area, volume


def length(directions):
    return np.linalg.norm(directions, axis=1)


# -------------------------------------------------------------------------------------- text


def number(value):
    value = float(value)
    return "0" if abs(value) < 1e-12 else f"{value:.9g}"


def numbers(values):
    return " ".join(map(number, values))


def frames(stage):
    """None for the first frame, which counts when nobody names one, every frame where something changes, and one between."""
    everything = Usd.PrimRange.Stage(stage, Usd.TraverseInstanceProxies(Usd.PrimAllPrimsPredicate))
    changes = sorted({time for prim in everything for own in prim.GetAttributes() for time in own.GetTimeSamples()})
    between = [(changes[0] + changes[1]) / 2] if len(changes) > 1 else []
    return [None, *changes, *between]


def main():
    folder, *files = sys.argv[sys.argv.index("--") + 1 :]
    for file in files:
        stage = Usd.Stage.Open(file)
        for frame in frames(stage):
            time = Usd.TimeCode(stage.GetStartTimeCode() if frame is None else frame)
            name = f"{file.replace('/', '~')}@{'first' if frame is None else f'{frame:g}'}.txt"
            with (Path(folder) / name).open("w") as out:
                Reader(stage, time, out).read()


main()
