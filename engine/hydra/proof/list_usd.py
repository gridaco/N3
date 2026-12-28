"""List what is in USD files, read with nothing but OpenUSD's own Python classes.

    Blender -b --factory-startup --disable-autoexec --python-exit-code 1 -t 1 \\
        -P engine/hydra/proof/list_usd.py -- FOLDER MOMENTS FILE...

This is the second opinion on `examples/list.rs`. It prints the same columns, and one that says
what a skeleton has moved. But it asks UsdGeom, UsdLux and UsdSkel directly instead of Hydra, and
shares no code with the crate. Blender only lends its Python, which brings these classes and numpy;
nothing is loaded into Blender itself.

Writes one text file into FOLDER for every scene and frame, or for so many frames of each scene
if MOMENTS is not zero. `compare.py` starts this and says where the two lists differ.
"""

from pathlib import Path
import sys

import numpy as np
from pxr import Gf, Usd, UsdGeom, UsdLux, UsdRender, UsdShade, UsdSkel, Vt


# A prototype may be a mere class or override, which is not part of the scene by itself.
IN_SCENE = Usd.TraverseInstanceProxies(Usd.PrimDefaultPredicate)
IN_PROTOTYPE = Usd.TraverseInstanceProxies(Usd.PrimIsActive & Usd.PrimIsLoaded)

SHOWN, NOT_SHOWN = ("default", "render"), ("proxy", "guide")  # purposes
SOLIDS = ("Sphere", "Cube", "Cylinder", "Cylinder_1", "Cone", "Capsule", "Capsule_1", "Plane")
SURFACES = (
    "UsdPreviewSurface",
    "ND_UsdPreviewSurface_surfaceshader",
    "ND_open_pbr_surface_surfaceshader",
    "ND_standard_surface_surfaceshader",
    "ND_surface_unlit",
)
# Nodes that read where on a picture something is, and which of their inputs has the name for it.
READS_PLACES = {"UsdPrimvarReader_float2": "varname", "ND_geompropvalue_vector2": "geomprop"}
LINEAR = Gf.ColorSpace("lin_rec709_scene")
# The same normal of a point comes out a little different at two corners when a skeleton moves it, but
# not as much as this.
SAME = 1e-4


class Group:
    """Things that are placed together: the whole scene, or one prototype with all its copies."""

    def __init__(self, root, names, places, colors, outer, instancer, key):
        self.root = root
        self.names = names  # one for each copy, to put in front of the path inside
        self.places = places  # from the root to the world in meters with Y up, for row vectors
        self.colors = colors  # what each copy hands down to shapes without a color, or None
        self.outer = outer  # the group the instancer is in
        self.instancer = instancer
        self.key = key  # tells apart two uses of the same prototype

    def inside(self, path):
        return path.pathString.removeprefix(self.root.GetPath().pathString.rstrip("/"))


class Reader:
    def __init__(self, stage, time, out):
        self.stage, self.time, self.out = stage, time, out
        self.moved, self.left_behind, self.not_turned, self.by_face = move_by_bones(stage, time)
        self.meters = UsdGeom.GetStageMetersPerUnit(stage)
        self.transforms = UsdGeom.XformCache(time)
        self.copies = {}  # lists of an instancer by its path; several native instances share them
        self.said = set()  # what is already in the list of missing things

    def read(self):
        to_ours = np.eye(4)
        if UsdGeom.GetStageUpAxis(self.stage) == UsdGeom.Tokens.z:
            to_ours[:3, :3] = [[1, 0, 0], [0, 0, -1], [0, 1, 0]]
        to_ours[:3, :3] *= self.meters
        whole = Group(self.stage.GetPseudoRoot(), [""], to_ours[None], None, None, None, "")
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
                prim,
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
            pieces = self.mesh(prim, group)
        elif prim.IsA(UsdGeom.BasisCurves):
            pieces = self.strands(prim, group)
        elif prim.GetTypeName() in SOLIDS:
            pieces = self.solid(prim, group)
        else:
            return self.missing(prim, group, prim.GetTypeName())
        if pieces and prim.HasAPI(UsdLux.LightAPI):
            self.missing(prim, group, "its light")
        for material, *facts in pieces or ():
            self.piece(prim, group, material, *facts)
        return None

    def piece(self, prim, group, material, triangles, reach, area, volume, normals, colors):
        """What of a shape has one material, once for each copy."""
        shown = False
        if material:
            name = self.name(material.GetPrim(), group)
            if name not in self.said:
                self.said.add(name)
                self.line("material", *name)
            shown = has_surface(material, self.time)
            if not shown:
                self.missing(material.GetPrim(), group, "a surface")
            for wanted in places_on_pictures(material, self.time) if shown else ():
                if not self.has(wanted, prim, group):
                    self.missing(prim, group, f"places called {wanted}")

        places = self.place(prim, group)
        low, high = -reach(-places[:, :3, :3]) + places[:, 3, :3], reach(places[:, :3, :3]) + places[:, 3, :3]
        mirrored = np.linalg.det(places[:, :3, :3]) < 0
        path = group.inside(prim.GetPath())
        for copy, name in enumerate(group.names):
            if not places[copy, :3, :3].any():
                continue  # shrunk to a point, so there is nothing to see
            color = colors
            if shown:
                color = "-"  # the material has its own
            elif color == "-" and group.colors is not None:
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
                "moved" if self.is_moved(prim) else "-",
            )

    def is_moved(self, prim):
        return any(prim.GetPath().HasPrefix(root) for root in self.moved)

    def has(self, name, prim, group):
        """Whether a shape has values under a name, by itself, from what it is in, or from its copies."""
        while prim:
            primvar = UsdGeom.PrimvarsAPI(prim).FindPrimvarWithInheritance(name)
            if primvar and primvar.HasValue():
                return True
            prim, group = group.instancer, group.outer
        return False

    def mesh(self, prim, group):
        mesh = UsdGeom.Mesh(prim)
        points = np.array(mesh.ComputePointsAtTime(self.time, self.time) or [], "f4").reshape(-1, 3)
        counts = np.array(mesh.GetFaceVertexCountsAttr().Get(self.time) or [], "i8")
        corners = np.array(mesh.GetFaceVertexIndicesAttr().Get(self.time) or [], "i8")
        fits = counts.sum() == len(corners) and (counts >= 0).all() and ((corners >= 0) & (corners < len(points))).all()
        if not fits:
            return self.missing(prim, group, "a mesh that contradicts itself")
        solid = counts >= 3
        solid[np.array(mesh.GetHoleIndicesAttr().Get(self.time) or [], "i8")] = False
        pieces = [(m, Faces(points.astype("f8"), counts, corners, solid & mine)) for m, mine in self.materials(prim, len(counts))]
        pieces = [(material, faces) for material, faces in pieces if len(faces.used)]
        if not pieces:
            return None

        normals = None
        if mesh.GetSubdivisionSchemeAttr().Get(self.time) == UsdGeom.Tokens.none:
            primvar = UsdGeom.PrimvarsAPI(prim).GetPrimvar("normals")  # wins over the plain attribute
            if primvar and primvar.HasValue():
                values, spread = primvar.ComputeFlattened(self.time), primvar.GetInterpolation()
            else:
                values, spread = mesh.GetNormalsAttr().Get(self.time), mesh.GetNormalsInterpolation()
            if values:
                values = np.array(values, "f4")
                lengths = np.linalg.norm(values, axis=1, keepdims=True)
                normals = np.divide(values, lengths, np.zeros_like(values), where=lengths > 0), spread
                if prim.GetPath() in self.not_turned:
                    self.missing(prim, group, "the normals of its blend shapes")
                if prim.GetPath() in self.by_face:
                    self.missing(prim, group, "normals that do not belong to its points")
        else:
            self.missing(prim, group, "smoothing")
        primvar = self.closest(prim, group)
        colors = primvar and (self.linear(primvar), primvar.GetInterpolation())

        outside = -1 if mesh.GetOrientationAttr().Get(self.time) == UsdGeom.Tokens.leftHanded else 1
        out = []
        same = SAME if self.is_moved(prim) else None
        for material, faces in pieces:
            if needs_volume(material, self.time) and faces.has_boundary(points):
                self.missing(prim, group, "open edges in a subsurface material")
            told = [
                faces.summary(*normals, same) if normals else "-",
                faces.summary(*colors, None) if colors else "-",
            ]
            for position, what in enumerate(("normals", "colors")):
                # Nobody needs the colors when the material has its own.
                if told[position] is None and not (what == "colors" and has_surface(material, self.time)):
                    self.missing(prim, group, f"{what} that do not fit")
            told = [text or "-" for text in told]
            out.append((material, faces.triangles, faces.reach, faces.area, outside * faces.volume, *told))
        return out

    def materials(self, prim, count):
        """Which faces have which material. Those that no part names have the material of the mesh."""
        found = {}
        parts = UsdShade.MaterialBindingAPI(prim).GetMaterialBindSubsets()
        parts = [(part.GetPrim(), part.GetIndicesAttr().Get(self.time) or []) for part in parts]
        for who, faces in [(prim, range(count)), *sorted(parts, key=lambda part: str(part[0].GetPath()))]:
            faces = np.array(faces, "i8")
            for _, others in found.values():
                others[faces] = False
            material = bound_material(who)
            path = material.GetPath() if material else None
            found.setdefault(path, (material, np.zeros(count, bool)))[1][faces] = True
        return found.values()

    def strands(self, prim, group):
        """Check the linear wires in the museum against the authored knots and widths."""
        curves = UsdGeom.BasisCurves(prim)
        attrs = UsdGeom.PrimvarsAPI(prim)
        own = attrs.FindPrimvarWithInheritance("widths")
        if own and own.HasValue():
            widths, spread = own.ComputeFlattened(self.time), own.GetInterpolation()
        else:
            widths, spread = curves.GetWidthsAttr().Get(self.time), curves.GetWidthsInterpolation()
        if not widths or curves.GetNormalsAttr().Get(self.time) or attrs.HasPrimvar("normals"):
            return self.missing(prim, group, "curves without widths or with normals")
        counts = np.array(curves.GetCurveVertexCountsAttr().Get(self.time) or [], "i8")
        points = np.array(curves.GetPointsAttr().Get(self.time) or [], "f4").reshape(-1, 3)
        if not len(counts) or counts.sum() != len(points) or (counts < 2).any():
            return self.missing(prim, group, "curve topology")
        if curves.GetTypeAttr().Get(self.time) != "linear":
            raise NotImplementedError("The independent knot comparison covers linear curves. Cubics have stage tests.")
        indices = np.arange(len(points))
        if curves.GetWrapAttr().Get(self.time) == "periodic":
            ends = counts.cumsum()
            indices = np.insert(indices, ends, ends - counts)
            points = points[indices]

        def at_points(values, interpolation):
            if interpolation == "constant" and len(values) == 1:
                return np.repeat(values, len(indices), axis=0)
            if interpolation == "uniform" and len(values) == len(counts):
                return np.repeat(values, counts, axis=0)[indices]
            if interpolation in ("vertex", "varying") and len(values) == counts.sum():
                return values[indices]
            return None

        diameters = at_points(np.array(widths, "f8"), spread)
        if diameters is None or not np.isfinite(diameters).all() or diameters.min() < 0:
            return self.missing(prim, group, "curve widths")
        for name, place in zip(group.names, self.place(prim, group)):
            if place[:3, :3].any():
                self.line("curves", name + group.inside(prim.GetPath()), str(len(counts)), str(len(points)),
                          number(diameters.min()), number(diameters.max()), number(diameters.sum()))
        material, colors = bound_material(prim), "-"
        color = self.closest(prim, group)
        if color and not has_surface(material, self.time):
            values = at_points(self.linear(color), color.GetInterpolation())
            if values is None:
                self.missing(prim, group, "curve colors")
            elif color.GetInterpolation() == "constant":
                colors = f"all {numbers(values[0])}"
            else:
                colors = f"{len(values)} {numbers(values.sum(axis=0, dtype='f8'))}"

        def reach(directions):
            return (points @ directions).max(1)
        return [(material, 0, reach, 0, 0, "-", colors)]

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
        if prim.GetPath() in self.left_behind:
            self.missing(prim, group, "its bones")
        material = bound_material(prim)
        colors, primvar = "-", self.closest(prim, group)
        if has_surface(material, self.time):
            primvar = None
        if primvar and primvar.GetInterpolation() != UsdGeom.Tokens.constant:
            self.missing(prim, group, "colors along a solid")
        elif primvar:
            values = self.linear(primvar)
            if len(values) == 1:
                colors = f"all {numbers(values[0])}"
            else:
                self.missing(prim, group, "colors that do not fit")
        return [(material, kind, *facts, "-", colors)]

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
        is_dome = kind in ("DomeLight", "DomeLight_1")
        if not is_dome and kind not in LIGHTS:
            return self.missing(prim, group, kind)
        light = UsdLux.LightAPI(prim)
        color = np.array([light.GetColorAttr().Get(self.time)], "f4")
        radiance = self.converted(color, light.GetColorAttr())[0] * value("inputs:intensity", 1.0)
        radiance = radiance * 2.0 ** value("inputs:exposure", 0.0)
        if value("inputs:enableColorTemperature", False):
            radiance = radiance * np.array(UsdLux.BlackbodyTemperatureAsRgb(value("inputs:colorTemperature", 6500.0)))

        # Only a light with a ShapingAPI has a cone. It is 90 degrees wide when nobody says anything.
        cone = np.clip(value("inputs:shaping:cone:angle", 180.0), 0, 180)
        softness = np.clip(value("inputs:shaping:cone:softness", 0.0), 0, 1)
        focus = max(value("inputs:shaping:focus", 0.0), 0.0)
        beam = None
        if cone < 180 or softness > 0 or focus > 0:
            tint = prim.GetAttribute("inputs:shaping:focusTint")
            tint = self.converted(np.array([tint.Get(self.time)], "f4"), tint)[0] if tint else (0, 0, 0)
            beam = number(np.radians(cone)), number(softness), number(focus), numbers(tint)

        picture = value("inputs:texture:file", None)
        has_picture = bool(picture and picture.path)
        # A dome can show a picture that is there and laid out like a map of the world. With another one it is dark.
        is_known = value("inputs:texture:format", "automatic") in ("automatic", "latlong")
        is_shown = is_dome and has_picture and bool(picture.resolvedPath) and is_known

        asks_for = {
            "a picture": has_picture and not is_shown,
            "a light profile": bool(getattr(value("inputs:shaping:ies:file", None), "path", "")),
            "a cone": is_dome and beam is not None,
            "other reflections": value("inputs:diffuse", 1.0) != 1 or value("inputs:specular", 1.0) != 1,
            "no shadows": not value("inputs:shadow:enable", True),
            "other shadows": any(value("inputs:shadow:color", (0, 0, 0))) or value("inputs:shadow:distance", -1.0) >= 0,
            "only some objects": not (
                self.is_for_all(light.GetLightLinkCollectionAPI()) and self.is_for_all(light.GetShadowLinkCollectionAPI())
            ),
            "filters": bool(light.GetFiltersRel().GetForwardedTargets()),
            "portals": is_dome and bool(prim.GetRelationship("portals").GetForwardedTargets()),
        }
        for what in (what for what, asked in asks_for.items() if asked):
            self.missing(prim, group, what)
        if is_dome and has_picture and not is_shown:
            return None

        names = [name + group.inside(prim.GetPath()) for name in group.names]
        for name, place in zip(names, self.place(prim, group)):
            if is_dome:
                turn = place[:3, :3]
                pole = value("poleAxis", "scene") if kind == "DomeLight_1" else "Y"
                if pole == "Z" or (pole == "scene" and UsdGeom.GetStageUpAxis(self.stage) == UsdGeom.Tokens.z):
                    turn = np.array([[1, 0, 0], [0, 0, 1], [0, -1, 0]]) @ turn  # brings the picture's top, +Y, to +Z
                axes = numbers(unit(turn[0])), numbers(unit(turn[1]))
                self.line("dome", name, *axes, numbers(radiance), "true", str(is_shown).lower())
                continue

            form, *sizes = LIGHTS[kind]
            sizes = [value(f"inputs:{size}", None) for size in sizes]
            normalize = value("inputs:normalize", False)
            if not all(sizes) and not normalize and kind != "DistantLight":
                self.missing(prim, group, "a light without a size")
                continue
            word, size, as_it_is, *columns = form(place, *sizes)
            if not as_it_is:
                # Copies can be stretched each in its own way, so this has a key of its own.
                self.line("missing", f"{self.name(prim, group)[0]} (form)", name, "its true form")
            one = radiance
            if normalize or not all(sizes):
                one = radiance / (size if kind == "DistantLight" else size / self.meters**2)
            seen = str(all(sizes)).lower()  # a size of ours is for nobody to see
            aim = (numbers(-unit(place[2, :3])), *beam) if beam else "-" * 5
            self.line(word, name, *(numbers(np.atleast_1d(column)) for column in columns), numbers(one), seen, *aim)
        return None

    def is_for_all(self, collection):
        rules = collection.ComputeMembershipQuery().GetAsPathExpansionRuleMap()
        return {str(path): str(rule) for path, rule in rules.items()} == {"/": "expandPrims"}

    def camera(self, prim, group):
        camera = UsdGeom.Camera(prim)
        lens = camera.GetCamera(self.time)
        window, clip = lens.frustum.window, lens.clippingRange
        flat = lens.projection == Gf.Camera.Orthographic
        blurs = lens.fStop > 0 and lens.focusDistance > 0
        if flat and blurs:
            self.missing(prim, group, "focus")
        if camera.GetShutterCloseAttr().Get(self.time) > camera.GetShutterOpenAttr().Get(self.time):
            self.missing(prim, group, "motion blur")
        if lens.clippingPlanes:
            self.missing(prim, group, "clipping planes")
        for name, place in zip(group.names, self.place(prim, group)):
            back = place[2, :3] / np.linalg.norm(place[2, :3])
            up = place[1, :3] - place[1, :3] @ back * back
            up /= np.linalg.norm(up)
            axes = np.array([np.cross(up, back), up, -back])
            # All of its lengths are in the unit of the file, however large the camera itself is. So OpenUSD's
            # own frustum leaves its size out as well. But if it is mirrored, so is the picture.
            size = np.array([np.sign(axes[0] @ place[0, :3]), 1.0]) * (self.meters if flat else 1.0)
            opening = lens.focalLength * Gf.Camera.FOCAL_LENGTH_UNIT / lens.fStop if blurs and not flat else 0
            self.line(
                "camera",
                name + group.inside(prim.GetPath()),
                numbers(place[3, :3]),
                numbers(axes[0]),
                numbers(axes[1]),
                "orthographic" if flat else "perspective",
                numbers(np.array(window.min) * size),
                numbers(np.array(window.max) * size),
                number(clip.min * self.meters),
                number(clip.max * self.meters),
                number(camera.ComputeLinearExposureScale(self.time)),
                number(opening / 2 * self.meters),
                number(lens.focusDistance * self.meters if opening else 0),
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


# --------------------------------------------------------------------------------- materials


def bound_material(prim):
    return UsdShade.MaterialBindingAPI(prim).ComputeBoundMaterial(UsdShade.Tokens.full)[0] or None


def known_surface(shader, time):
    """Read simple MaterialX surface constructors, leaving composite lobes to the fallback."""
    kind = shader.GetIdAttr().Get()
    if kind != "ND_surface":
        return kind in SURFACES
    opacity = shader.GetInput("opacity")
    if opacity and not opacity.HasConnectedSource() and opacity.Get(time) == 0:
        return True
    found = False
    for name, expected in (("bsdf", "ND_oren_nayar_diffuse_bsdf"), ("edf", "ND_uniform_edf")):
        port = shader.GetInput(name)
        if not port or not (port.GetAttr().HasAuthoredConnections() or port.GetAttr().HasValue()):
            continue
        sources = port.GetValueProducingAttributes()
        if len(sources) != 1 or sources[0].GetName() != "outputs:out":
            return False
        lobe = UsdShade.Shader(sources[0].GetPrim())
        if not lobe or lobe.GetIdAttr().Get() != expected:
            return False
        roughness = lobe.GetInput("roughness")
        if roughness and (roughness.HasConnectedSource() or roughness.Get(time) not in (None, 0)):
            return False
        found = True
    return found


def surface(material, time):
    """What the material looks like, for renderers that know MaterialX or for all, if we know that."""
    sources = (material.ComputeSurfaceSource(name) for name in ("mtlx", "")) if material else ()
    return next((shader for shader, _, _ in sources if shader and known_surface(shader, time)), None)


def needs_volume(material, time):
    """Check the authored subsurface amounts on the standard materials of the proof scenes."""
    shader = surface(material, time)
    if not shader:
        return False

    def given(name, default):
        port = shader.GetInput(name)
        values = port.GetValueProducingAttributes() if port else ()
        value = values[0].Get(time) if len(values) == 1 else None
        return default if value is None else value

    kind = shader.GetIdAttr().Get()
    if kind == "ND_standard_surface_surfaceshader":
        return given("subsurface", 0) > 0 and given("subsurface_scale", 1) > 0 and not given("thin_walled", False)
    if kind == "ND_open_pbr_surface_surfaceshader":
        return (given("subsurface_weight", 0) > 0 and given("subsurface_radius", 1) > 0
                and not given("geometry_thin_walled", False))
    return False


def has_surface(material, time):
    return surface(material, time) is not None


def places_on_pictures(material, time):
    """The names of the places that the nodes of a material read from a shape. Nodes of MaterialX that
    look for `st` by themselves have tests in the crate."""
    names, seen, nodes = set(), set(), [surface(material, time)]
    while nodes:
        node = nodes.pop()
        if node.GetPath() in seen:
            continue
        seen.add(node.GetPath())
        has_name = READS_PLACES.get(node.GetIdAttr().Get())
        for given in node.GetInputs():
            for source in given.GetValueProducingAttributes():
                if UsdShade.Utils.GetType(source.GetName()) == UsdShade.AttributeType.Output:
                    nodes.append(UsdShade.Shader(source.GetPrim()))
                elif given.GetBaseName() == has_name:
                    names.add(str(source.Get()))
    return sorted(names)


# ------------------------------------------------------------------------------------ meshes


class Faces:
    """Measures some faces of a mesh without cutting anything but quads, whose cut has a rule."""

    def __init__(self, points, counts, corners, keep):
        self.sizes = {"constant": 1, "uniform": len(counts), "varying": len(points), "vertex": len(points)}
        self.sizes["faceVarying"] = len(corners)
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
            # Others may be bent, which makes them larger.
            whole = fan.sum(0)
            is_fan = ((fan * whole).sum(2) > 0).all(0)
            parts = np.linalg.norm(fan, axis=2).sum(0)
            self.area += np.where(is_fan, parts, np.linalg.norm(whole, axis=1)).sum() / 2
            self.volume += (whole * polygons[:, 0]).sum() / 6

    def has_boundary(self, points):
        """Count polygon sides in position space, independent of triangulation and seams."""
        sides = {}
        for index, face in enumerate(self.faces):
            other = index + 1
            if other == len(self.faces) or self.faces[other] != face:
                other = index
                while other and self.faces[other-1] == face:
                    other -= 1
            a, b = tuple(points[self.used[index]]), tuple(points[self.used[other]])
            if a != b:
                edge = min(a, b), max(a, b)
                sides[edge] = sides.get(edge, 0) + 1
        return 1 in sides.values()

    def reach(self, directions):
        """How far the points go along the columns of some matrices."""
        step = max(1, 2_000_000 // len(self.reached))
        parts = [directions[at : at + step] for at in range(0, len(directions), step)]
        return np.concatenate([(self.reached @ part).max(1) for part in parts])

    def summary(self, values, spread, same):
        """Sums up which values belong to which points. Nothing when their number does not fit.
        Those of a point that are as close as `same` can count as one."""
        if len(values) != self.sizes[spread]:
            return None
        if spread == "constant":
            return f"all {numbers(values[0])}"
        pick = {"uniform": self.faces, "varying": self.used, "vertex": self.used, "faceVarying": self.places}[spread]
        bits = np.ascontiguousarray(values[pick], "f4").view("i4")
        pairs = np.unique(np.column_stack([self.used.astype("i4"), bits]), axis=0)
        who, values = pairs[:, 0], np.ascontiguousarray(pairs[:, 1:]).view("f4").astype("f8")
        keep = np.ones(len(who), bool)
        starts = np.flatnonzero(np.r_[True, who[1:] != who[:-1], True])
        for one in np.flatnonzero(np.diff(starts) > 1) if same else ():
            first = starts[one]
            for this in range(first + 1, starts[one + 1]):
                others = first + np.flatnonzero(keep[first:this])
                keep[this] = (np.abs(values[others] - values[this]).max(1) > same).all()
        who, values = who[keep], values[keep]
        twist = np.cross(self.seen_from_middle[who], values)
        return f"{len(who)} {numbers(values.sum(0))} {numbers(twist.sum(0))}"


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


# ------------------------------------------------------------------------------------ lights
#
# Each gives its word in the list, what `normalize` divides by, whether it can be shown as it
# is, and its columns. Places turn row vectors, so the rows of one are where the axes go.

TINY = 1e-5  # meters or radians, for lights that have no size but give light all the same


def rectangle_light(place, width, height):
    right, up = edge(place[0, :3], width), edge(place[1, :3], height)
    if np.linalg.det(place[:3, :3]) < 0:
        right = -right  # the same rectangle, described so that it still shines along its -Z
    area = np.linalg.norm(np.cross(right, up))
    return "rectangle", area, is_square(right, up), place[3, :3], right, up - up @ unit(right) * unit(right)


def disk_light(place, radius):
    a, b = 2 * edge(place[0, :3], radius), 2 * edge(place[1, :3], radius)
    faces = unit(np.cross(a, b))
    if faces @ place[2, :3] > 0:
        faces = -faces
    # Which two widths are named does not matter as long as these sums are the same.
    widths = [*(a * a + b * b), *(a * np.roll(a, -1) + b * np.roll(b, -1))]
    return "disk", np.pi / 4 * np.linalg.norm(np.cross(a, b)), True, place[3, :3], faces, widths


def sphere_light(place, radius):
    x, y, z = (edge(axis, radius) for axis in place[:3, :3])
    round_all_over = all(is_square(a, b) and is_even(a, b) for a, b in ((x, y), (y, z), (z, x)))
    squares = length(np.array([np.cross(x, y), np.cross(y, z), np.cross(z, x)]))
    square = np.mean(squares**1.6) ** (1 / 1.6)  # the usual formula for the surface of an egg
    return "ball", 4 * np.pi * square, round_all_over, place[3, :3], np.sqrt(square)


def cylinder_light(place, long, radius):
    along, y, z = edge(place[0, :3], long), edge(place[1, :3], radius), edge(place[2, :3], radius)
    round_ends = is_even(y, z) and is_square(y, z) and is_square(along, y) and is_square(along, z)
    # Seen along the tube its ends are ellipses. The way around one, in many small steps.
    y, z = (axis - axis @ unit(along) * unit(along) for axis in (y, z))
    turns = np.arange(1000)[:, None] / 1000 * 2 * np.pi
    around = 2 * np.pi * length(z * np.cos(turns) - y * np.sin(turns)).mean()
    return "tube", around * np.linalg.norm(along), round_ends, place[3, :3], along, around / (2 * np.pi)


def distant_light(place, angle):
    half = np.radians(min(angle, 360)) / 2 if angle else TINY / 2
    size = np.pi * (np.sin(half) ** 2 if half <= np.pi / 2 else 2 - np.sin(half) ** 2)
    return "sun", size, True, -unit(place[2, :3]), 2 * half


LIGHTS = {
    "RectLight": (rectangle_light, "width", "height"),
    "DiskLight": (disk_light, "radius"),
    "SphereLight": (sphere_light, "radius"),
    "CylinderLight": (cylinder_light, "length", "radius"),
    "DistantLight": (distant_light, "angle"),
}


def edge(axis, size):
    return axis * size if size else unit(axis) * TINY


def unit(vector):
    return vector / np.linalg.norm(vector)


def is_square(a, b):
    return abs(unit(a) @ unit(b)) < 1e-5


def is_even(a, b):
    return abs(np.linalg.norm(a) / np.linalg.norm(b) - 1) < 1e-5


# -------------------------------------------------------------------------------------- text


def number(value):
    value = float(value)
    return "0" if abs(value) < 1e-12 else f"{value:.9g}"


def numbers(values):
    return " ".join(map(number, values))


def frames(stage, moments):
    """None for the first frame, which counts when nobody names one, every frame where something changes, and one between."""
    everything = Usd.PrimRange.Stage(stage, Usd.TraverseInstanceProxies(Usd.PrimAllPrimsPredicate))
    changes = sorted({time for prim in everything for own in prim.GetAttributes() for time in own.GetTimeSamples()})
    between = [(changes[0] + changes[1]) / 2] if len(changes) > 1 else []
    if moments and len(changes) > moments:
        changes = [changes[round(i)] for i in np.linspace(0, len(changes) - 1, moments)]
    return [None, *changes, *between]


def move_by_bones(stage, time):
    """Has USD's own code move whatever skeletons and blend shapes move. After that, all meshes are ordinary ones.
    Returns under which prims those are.

    There are two things that we do not show yet, so it must not do them either: solids that bones hold, and normals
    that come with blend shapes. It also returns where those solids are, the meshes with such normals, and those with
    normals that nobody turns because they do not belong to points."""
    # Without this, what is written there lands at other frames.
    stage.GetSessionLayer().timeCodesPerSecond = stage.GetTimeCodesPerSecond()
    stage.SetEditTarget(stage.GetSessionLayer())
    everything = Usd.TraverseInstanceProxies(Usd.PrimDefaultPredicate)
    # Nobody can write into an instance, and each may have a pose of its own.
    while shared := [
        prim
        for prim in stage.Traverse()
        if prim.IsInstance() and any(inside.IsA(UsdSkel.Root) for inside in Usd.PrimRange(prim, everything))
    ]:
        for prim in shared:
            prim.SetInstanceable(False)
    # It only moves points at frames for which the animation has values.
    for prim in [prim for prim in stage.Traverse() if prim.IsA(UsdSkel.Animation)]:
        for own in prim.GetAttributes():
            if own.GetNumTimeSamples():
                own.Set(own.Get(time), time)
    with_normals = set()
    for prim in [prim for prim in stage.Traverse() if prim.IsA(UsdSkel.BlendShape)]:
        for own in prim.GetAttributes():
            if own.GetName().endswith("normalOffsets") and own.Get():
                if np.any(own.Get()):
                    with_normals.add(prim.GetPath())
                own.Block()
    roots = [UsdSkel.Root(prim) for prim in stage.Traverse() if prim.IsA(UsdSkel.Root)]
    left_behind, not_turned, by_face = set(), set(), set()
    for prim, bones, moving in things_with_skeletons(roots):
        binding = UsdSkel.BindingAPI(prim)
        shapes = zip(binding.GetBlendShapesAttr().Get() or [], binding.GetBlendShapeTargetsRel().GetForwardedTargets())
        if any(name in moving and path in with_normals for name, path in shapes):
            not_turned.add(prim.GetPath())
        if not bones:
            continue
        if not prim.IsA(UsdGeom.PointBased):
            left_behind.add(prim.GetPath())
            binding.GetJointIndicesAttr().Block()
            continue
        # It only knows the plain attribute, but the other one wins over that. What is in the session layer, it removes
        # before it writes there.
        mesh, normals = UsdGeom.PointBased(prim), UsdGeom.PrimvarsAPI(prim).GetPrimvar("normals")
        if normals and normals.HasValue():
            with Usd.EditContext(stage, stage.GetRootLayer()):
                mesh.GetNormalsAttr().Set(Vt.Vec3fArray.FromNumpy(np.array(normals.ComputeFlattened(time), "f4")), time)
                mesh.SetNormalsInterpolation(normals.GetInterpolation())
            normals.GetAttr().Block()
        if bones != UsdGeom.Tokens.constant and mesh.GetNormalsInterpolation() in ("constant", "uniform"):
            by_face.add(prim.GetPath())
    for root in roots:
        assert UsdSkel.BakeSkinning(root, Gf.Interval(time.GetValue())), root.GetPath()
    return [root.GetPath() for root in roots], left_behind, not_turned, by_face


def things_with_skeletons(roots):
    """Everything that has a skeleton, how its bones hold it, and the names of the blend shapes that its animation
    moves. It may not have any bones."""
    known = UsdSkel.Cache()
    for root in roots:
        known.Populate(root, Usd.PrimDefaultPredicate)
        for binding in known.ComputeSkelBindings(root, Usd.PrimDefaultPredicate):
            animation = known.GetSkelQuery(binding.GetSkeleton()).GetAnimQuery()
            moving = set(animation.GetBlendShapeOrder() if animation else ())
            for thing in binding.GetSkinningTargets():
                yield thing.GetPrim(), thing.HasJointInfluences() and thing.GetInterpolation(), moving


def main():
    folder, moments, *files = sys.argv[sys.argv.index("--") + 1 :]
    for file in files:
        for frame in frames(Usd.Stage.Open(file), int(moments)):
            stage = Usd.Stage.Open(file)
            time = Usd.TimeCode(stage.GetStartTimeCode() if frame is None else frame)
            name = f"{file.replace('/', '~')}@{'first' if frame is None else f'{frame:g}'}.txt"
            with (Path(folder) / name).open("w") as out:
                Reader(stage, time, out).read()


main()
