"""Walks a USD scene and puts everything it shows into Blender.

USD is read with its own library and turned into Blender objects by the written rules.
Blender's USD importer is not used: it reads display colors, copies inside copies and
transforms that ignore their parents differently, so it cannot serve as a reference.
"""

import bpy
import numpy as np
from mathutils import Matrix
from pxr import Gf, Kind, Sdf, Usd, UsdGeom, UsdLux, Vt

from . import lights, rules, shapes
from .materials import Materials
from .objects import DEEPEST, Copies, Group, Objects

# Blender's up is Z. USD's (x, y, z) with Y up is Blender's (x, -z, y).
Y_UP = Matrix(((1, 0, 0, 0), (0, 0, -1, 0), (0, 1, 0, 0), (0, 0, 0, 1)))

IN_SCENE = Usd.TraverseInstanceProxies(Usd.PrimDefaultPredicate)
# USD recommends a class or a mere override around prototypes, so that they are not part of the scene by themselves.
IN_PROTOTYPE = Usd.TraverseInstanceProxies(Usd.PrimIsActive & Usd.PrimIsLoaded)
LINEAR = Gf.ColorSpace(Gf.ColorSpaceNames.LinearRec709)


def matrix(gf):
    """USD multiplies rows, Blender columns."""
    return Matrix([[gf[column][row] for column in range(4)] for row in range(4)])


class Scene:
    """One moment of a USD scene, on its way into Blender."""

    def __init__(self, path, frame, lights_in_view):
        self.stage = Usd.Stage.Open(path)
        self.time = Usd.TimeCode(frame)
        self.meters = UsdGeom.GetStageMetersPerUnit(self.stage)
        up = Y_UP if UsdGeom.GetStageUpAxis(self.stage) == UsdGeom.Tokens.y else Matrix.Identity(4)
        self.base = Matrix.Scale(self.meters, 4) @ up
        self.lights_in_view = lights_in_view
        self.suns = []  # (prim, direction toward it, half its width), for the camera to look for them
        self.notes = {}
        self.objects = Objects()
        self.materials = Materials(self)
        self.meshes = {}
        self.prototypes = {}

    def value(self, prim, name, default=None):
        attribute = prim.GetAttribute(name)
        value = attribute.Get(self.time) if attribute else None
        return default if value is None else value

    def linear(self, attribute, colors):
        """Colors as linear Rec. 709, which is also what USD takes them for when nobody says anything."""
        name = Usd.ColorSpaceAPI.ComputeColorSpaceName(attribute, None)
        if name in rules.PLAIN_NUMBERS:
            return colors
        space = Usd.ColorSpaceAPI.ComputeColorSpace(attribute, None)
        if not space.GetName():
            self.note("Colors in a color space that nobody knows are used as linear Rec. 709.", attribute.GetPrim())
            return colors
        numbers = Vt.FloatArray.FromNumpy(np.array(colors, "f4").ravel())
        space.ConvertRGBSpan(LINEAR, numbers)
        return np.array(numbers).reshape(-1, 3).tolist()

    def color(self, prim, name, default):
        found = self.value(prim, name)
        return default if found is None else tuple(self.linear(prim.GetAttribute(name), [found])[0])

    def note(self, sentence, prim):
        """Remember something that is not drawn as the scene asks. Whoever compares pictures must see it."""
        paths = self.notes.setdefault(sentence, [])
        if str(prim.GetPath()) not in paths:
            paths.append(str(prim.GetPath()))

    def read(self):
        whole = Group(bpy.context.scene.collection, self.base, "")
        for child in self.stage.GetPseudoRoot().GetFilteredChildren(IN_SCENE):
            show(self, child, self.base, "default", whole)
        for (path, *_), prototype in self.prototypes.items():
            if prototype.depth > DEEPEST:
                self.note(f"Copies that are more than {DEEPEST} instancers deep are missing.", self.stage.GetPrimAtPath(path))


def show(scene, prim, place, purpose, group):
    """Put a prim and everything under it into a group."""
    if UsdGeom.Imageable(prim):
        if scene.value(prim, "visibility") == "invisible":
            return
        if prim.GetAttribute("purpose").HasAuthoredValue():
            purpose = prim.GetAttribute("purpose").Get()  # what is below inherits it
    if has_stand_in(prim):
        scene.note("A model that is meant to be shown as cards, a box or its origin is drawn whole.", prim)
    moved = UsdGeom.Xformable(prim)
    if moved:
        start = group.origin if moved.GetResetXformStack() else place
        place = start @ matrix(moved.GetLocalTransformation(scene.time))
    if prim.IsA(UsdGeom.PointInstancer):
        return show_copies(scene, prim, place, group)  # what is below is only shown through the copies
    if purpose in ("default", "render"):
        if prim.HasAPI(UsdLux.LightAPI):
            lights.add(scene, prim, place, group)
        elif prim.IsA(UsdGeom.Gprim):
            shapes.add(scene, prim, place, group)
    for child in prim.GetFilteredChildren(IN_PROTOTYPE if group.used_by else IN_SCENE):
        if child.GetSpecifier() != Sdf.SpecifierClass:
            show(scene, child, place, purpose, group)


def has_stand_in(prim):
    """Whether USD wants something simpler to be shown in place of this model."""
    model = UsdGeom.ModelAPI(prim)
    asked = model.GetModelApplyDrawModeAttr().Get() or Usd.ModelAPI(prim).IsKind(Kind.Tokens.component)
    if not (asked and prim.HasAPI(UsdGeom.ModelAPI)):
        return False
    mode = None
    while prim and mode in (None, UsdGeom.Tokens.inherited):
        mode = UsdGeom.ModelAPI(prim).GetModelDrawModeAttr().Get()
        prim = prim.GetParent()
    return mode not in (None, UsdGeom.Tokens.inherited, UsdGeom.Tokens.default_)


def purpose_above(prim):
    """The purpose that a prim inherits. It goes by where the prim is in the file, also for a prototype: the copies that
    show it have no say."""
    while prim := prim.GetParent():
        if UsdGeom.Imageable(prim) and prim.GetAttribute("purpose").HasAuthoredValue():
            return prim.GetAttribute("purpose").Get()
    return "default"


def colors_of_copies(scene, prim, group, count):
    """The color that an instancer gives to each of its copies. The closest one wins, as with everything that USD passes
    down, so a shape uses it only when neither it nor anything around it has a color."""
    own = UsdGeom.PrimvarsAPI(prim).FindPrimvarWithInheritance("displayColor")
    if not own.HasValue():
        return [group.color] * count
    colors = own.ComputeFlattened(scene.time) or ()
    one_for_all = own.GetInterpolation() == UsdGeom.Tokens.constant
    if len(colors) != (1 if one_for_all else count):
        scene.note("Colors of copies whose number does not fit are left out.", prim)
        return [None] * count
    colors = [tuple(color) for color in scene.linear(own.GetAttr(), colors)]
    return colors * count if one_for_all else colors


def show_copies(scene, prim, place, group):
    instancer = UsdGeom.PointInstancer(prim)
    transforms = instancer.ComputeInstanceTransformsAtTime(
        scene.time, scene.time, UsdGeom.PointInstancer.ExcludeProtoXform, UsdGeom.PointInstancer.IgnoreMask
    )
    shown = instancer.ComputeMaskAtTime(scene.time)
    which = scene.value(prim, "protoIndices", ())
    colors = colors_of_copies(scene, prim, group, len(transforms))
    for own in UsdGeom.PrimvarsAPI(prim).GetPrimvarsWithAuthoredValues():
        if own.GetInterpolation() != UsdGeom.Tokens.constant and own.GetPrimvarName() != "displayColor":
            scene.note("Values that each copy brings for itself are left out, except for colors.", prim)
    alike = {}  # copies of the same original in the same color share one Blender collection
    for i in range(len(transforms)):
        if len(shown) == 0 or shown[i]:
            alike.setdefault((which[i], colors[i]), []).append(i)
    originals = instancer.GetPrototypesRel().GetForwardedTargets()
    for (position, color), indices in alike.items():
        if not 0 <= position < len(originals):
            continue
        path = originals[position]
        places = [place @ matrix(transforms[i]) for i in indices]
        original = scene.stage.GetPrimAtPath(path)
        shared = original.GetPrimInPrototype() if original.IsInstanceProxy() else original
        copies = Copies(group, group.path(prim), indices, np.array(places))
        purpose = purpose_above(original)
        key = (shared.GetPath(), purpose, color)
        prototype = scene.prototypes.get(key)
        if prototype:
            prototype.used_by.append(copies)
        else:
            collection = bpy.data.collections.new(original.GetName())
            prototype = scene.prototypes[key] = Group(collection, Matrix.Identity(4), str(path), color)
            prototype.used_by.append(copies)
            show(scene, original, Matrix.Identity(4), purpose, prototype)
        for copy in places:
            made = scene.objects.add("copy", None, copy, group)
            made.instance_type, made.instance_collection = "COLLECTION", prototype.collection
