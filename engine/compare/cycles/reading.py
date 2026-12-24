"""Walks a USD scene and puts everything it shows into Blender.

USD is read with its own library and turned into Blender objects by the written rules.
Blender's USD importer is not used: it reads display colors, copies inside copies and
transforms that ignore their parents differently, so it cannot serve as a reference.
"""

import bpy
import numpy as np
from mathutils import Matrix
from pxr import Sdf, Usd, UsdGeom, UsdLux

from . import lights, shapes
from .materials import Materials
from .objects import Copies, Group, Objects

# Blender's up is Z. USD's (x, y, z) with Y up is Blender's (x, -z, y).
Y_UP = Matrix(((1, 0, 0, 0), (0, 0, -1, 0), (0, 1, 0, 0), (0, 0, 0, 1)))

IN_SCENE = Usd.TraverseInstanceProxies(Usd.PrimDefaultPredicate)
# USD recommends a class or a mere override around prototypes, so that they are not part of the scene by themselves.
IN_PROTOTYPE = Usd.TraverseInstanceProxies(Usd.PrimIsActive & Usd.PrimIsLoaded)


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

    def note(self, sentence, prim):
        """Remember something that is not drawn as the scene asks. Whoever compares pictures must see it."""
        paths = self.notes.setdefault(sentence, [])
        if str(prim.GetPath()) not in paths:
            paths.append(str(prim.GetPath()))

    def read(self):
        whole = Group(bpy.context.scene.collection, self.base, "")
        for child in self.stage.GetPseudoRoot().GetFilteredChildren(IN_SCENE):
            show(self, child, self.base, "default", whole)


def show(scene, prim, place, purpose, group):
    """Put a prim and everything under it into a group."""
    if UsdGeom.Imageable(prim):
        if scene.value(prim, "visibility") == "invisible":
            return
        if prim.GetAttribute("purpose").HasAuthoredValue():
            purpose = prim.GetAttribute("purpose").Get()  # what is below inherits it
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


def purpose_above(prim):
    """The purpose that a prim inherits. It goes by where the prim is in the file, also for a prototype: the copies that
    show it have no say."""
    while prim := prim.GetParent():
        if UsdGeom.Imageable(prim) and prim.GetAttribute("purpose").HasAuthoredValue():
            return prim.GetAttribute("purpose").Get()
    return "default"


def show_copies(scene, prim, place, group):
    instancer = UsdGeom.PointInstancer(prim)
    transforms = instancer.ComputeInstanceTransformsAtTime(
        scene.time, scene.time, UsdGeom.PointInstancer.ExcludeProtoXform, UsdGeom.PointInstancer.IgnoreMask
    )
    shown = instancer.ComputeMaskAtTime(scene.time)
    which = scene.value(prim, "protoIndices", ())
    for own in UsdGeom.PrimvarsAPI(prim).GetPrimvarsWithAuthoredValues():
        if own.GetInterpolation() != UsdGeom.Tokens.constant:
            scene.note("Copies that each bring their own color or other values all look like the original.", prim)
    for position, path in enumerate(instancer.GetPrototypesRel().GetForwardedTargets()):
        indices = [i for i in range(len(transforms)) if which[i] == position and (len(shown) == 0 or shown[i])]
        if not indices:
            continue
        places = [place @ matrix(transforms[i]) for i in indices]
        original = scene.stage.GetPrimAtPath(path)
        shared = original.GetPrimInPrototype() if original.IsInstanceProxy() else original
        copies = Copies(group, group.path(prim), indices, np.array(places))
        purpose = purpose_above(original)
        key = (shared.GetPath(), purpose)
        prototype = scene.prototypes.get(key)
        if prototype:
            prototype.used_by.append(copies)
        else:
            collection = bpy.data.collections.new(original.GetName())
            prototype = scene.prototypes[key] = Group(collection, Matrix.Identity(4), str(path))
            prototype.used_by.append(copies)
            show(scene, original, Matrix.Identity(4), purpose, prototype)
        for copy in places:
            made = scene.objects.add("copy", None, copy, group)
            made.instance_type, made.instance_collection = "COLLECTION", prototype.collection
