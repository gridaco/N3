"""USD lights as Cycles lights with the same brightness, shape and spread.

Cycles never shows its lamps to the camera, but USD lights are seen. So a flat or round
light gets a stand-in of the same shape that only the camera sees.
"""

import math
from typing import NamedTuple

import bpy
import numpy as np
from mathutils import Matrix
from pxr import UsdLux

from . import rules, sky
from .materials import Surface
from .nodes import Nodes
from .shapes import AROUND, ball

SETTINGS_NOT_READ = {  # the neutral value of each; a light that asks for another one gets a note
    "diffuse": 1.0, "specular": 1.0, "treatAsPoint": False, "treatAsLine": False, "shaping:ies:file": None,
}  # fmt: skip


class Cone(NamedTuple):
    """How a light favors one direction: the `shaping` settings."""

    angle: float
    softness: float
    focus: float
    tint: tuple


def add(scene, prim, place, group):
    kind = prim.GetTypeName()
    setting = lambda name, default: scene.value(prim, f"inputs:{name}", default)
    warm = UsdLux.BlackbodyTemperatureAsRgb(setting("colorTemperature", 6500.0)) if setting("enableColorTemperature", False) else (1, 1, 1)
    color = scene.color(prim, "inputs:color", (1, 1, 1))
    light = rules.radiance(color, setting("intensity", 1.0), setting("exposure", 0.0), warm)
    report(scene, prim)
    if kind in ("DomeLight", "DomeLight_1"):
        return sky.add(scene, prim, light, place)
    if group.used_by:  # its size is only known when a copy is placed
        scene.note("A light that comes in copies can be too bright or too dark.", prim)
    # The size goes into the light itself, so what is left of the place only moves and turns it.
    turn = place.to_3x3()
    scale = [turn.col[i].length for i in range(3)]
    turn = Matrix([[turn[r][c] / scale[c] for c in range(3)] for r in range(3)])
    if max(abs(turn.col[a].dot(turn.col[b])) for a, b in ((0, 1), (0, 2), (1, 2))) > 1e-3:
        scene.note("A light that is stretched out of its shape keeps its straight form.", prim)
    straight = Matrix.Translation(place.translation) @ turn.to_4x4()
    if kind == "DistantLight":
        return add_sun(scene, prim, light, straight, setting("angle", 0.53), setting("normalize", False), group)
    sizes = {
        "RectLight": (setting("width", 1.0) * scale[0], setting("height", 1.0) * scale[1]),
        "DiskLight": (setting("radius", 0.5) * scale[0],),
        "SphereLight": (setting("radius", 0.5) * scale[0],),
        "CylinderLight": (setting("radius", 0.5) * scale[1], setting("length", 1.0) * scale[0]),
    }
    if kind not in sizes:
        return scene.note(f"Lights of the kind {kind} give no light.", prim)
    even = {"DiskLight": scale[:2], "SphereLight": scale, "CylinderLight": scale[1:]}.get(kind, scale[:1])
    if max(even) - min(even) > 1e-3 * max(even):
        scene.note("A round light that is stretched to an oval stays round.", prim)
    size = sizes[kind]
    area = rules.light_area(kind, *size)
    if setting("normalize", False):
        light = rules.normalized(light, area, scene.meters)
    cone = cone_of(scene, prim, setting)
    if kind == "CylinderLight":
        return add_glowing(scene, prim, tube(*size), light, cone, straight, group, gives_light=True)
    lamp = bpy.data.lights.new(prim.GetName(), "POINT" if kind == "SphereLight" else "AREA")
    if kind == "SphereLight":
        lamp.shadow_soft_size = size[0]
        lamp.use_soft_falloff = False
        points, counts, corners = ball(size[0])[:3]
    elif kind == "DiskLight":
        lamp.shape, lamp.size = "DISK", 2 * size[0]
        points, counts, corners = disk(size[0])
    else:
        lamp.shape, lamp.size, lamp.size_y = "RECTANGLE", *size
        points, counts, corners = rectangle(*size)
    lamp.energy, lamp.color = rules.lamp_watts(area), light
    if cone:
        nodes = Nodes(lamp.node_tree)
        glow = next(node for node in lamp.node_tree.nodes if node.type == "EMISSION")
        aim(nodes, glow, cone, (1, 1, 1))
    scene.objects.add(prim.GetName(), lamp, straight, group)
    if scene.lights_in_view:
        add_glowing(scene, prim, (points, counts, corners), light, cone, straight, group, gives_light=False)


def report(scene, prim):
    for name, neutral in SETTINGS_NOT_READ.items():
        value = scene.value(prim, f"inputs:{name}", scene.value(prim, name, neutral))
        if value != neutral and getattr(value, "path", True):  # an empty file name asks for nothing
            scene.note(f"The light setting “{name}” is left out.", prim)
    if prim.GetTypeName() == "RectLight" and getattr(scene.value(prim, "inputs:texture:file"), "path", ""):
        scene.note("A light that shows a picture shines in one color.", prim)
    api = UsdLux.LightAPI(prim)
    for links in (api.GetLightLinkCollectionAPI(), api.GetShadowLinkCollectionAPI()):
        if not links.GetIncludeRootAttr().Get() or links.GetExcludesRel().HasAuthoredTargets():
            scene.note("A light that is meant for some objects only shines on all of them.", prim)


def cone_of(scene, prim, setting):
    """The cone of a light, or nothing when it shines evenly to all sides."""
    names = ("shaping:cone:angle", "shaping:cone:softness", "shaping:focus")
    shaped = prim.HasAPI(UsdLux.ShapingAPI) or any(scene.value(prim, f"inputs:{name}") is not None for name in names)
    if not shaped:
        return None
    softness = min(max(setting(names[1], 0.0), 0.0), 1.0)
    tint = scene.color(prim, "inputs:shaping:focusTint", (0, 0, 0))
    return Cone(setting(names[0], 90.0), softness, max(setting(names[2], 0.0), 0.0), tint)


def add_sun(scene, prim, light, place, angle, normalize, group):
    spread, arriving = rules.distant_light(angle)
    if angle > 180:
        scene.note("A distant light wider than half the sky is drawn half a sky wide.", prim)
    lamp = bpy.data.lights.new(prim.GetName(), "SUN")
    lamp.angle, lamp.energy = min(spread, math.pi), 1.0
    lamp.color = light if normalize else tuple(value * arriving for value in light)
    scene.objects.add(prim.GetName(), lamp, place, group)
    if scene.lights_in_view and spread > 0:
        scene.suns.append((prim, place.to_3x3() @ Matrix.Identity(3).col[2], spread / 2))


def aim(nodes, glow, cone, light, front=1.0):
    """Give an emission node a cone and a focus by USD's rules. `front` is 0 where a surface is seen from behind."""
    axis = nodes.add("VectorTransform", vector_type="VECTOR", convert_from="OBJECT", convert_to="WORLD")
    nodes.put((0, 0, -1), axis.inputs[0])  # every light points along its own -Z
    leaving = nodes.add("NewGeometry").outputs["Incoming"]
    toward = nodes.vector("DOT_PRODUCT", leaving, nodes.vector("NORMALIZE", axis.outputs[0]))
    toward = nodes.math("MAXIMUM", nodes.math("MINIMUM", toward, 1.0), -1.0)
    off, edge = nodes.math("ARCCOSINE", toward), math.radians(cone.angle)
    if cone.softness > 0:
        start = edge * (1 - cone.softness)
        way = nodes.math("DIVIDE", nodes.math("SUBTRACT", off, start), edge - start)
        way = nodes.math("MINIMUM", nodes.math("MAXIMUM", way, 0.0), 1.0)
        fade = nodes.math("MULTIPLY", nodes.math("MULTIPLY", way, way), nodes.math("SUBTRACT", 3.0, nodes.math("MULTIPLY", way, 2.0)))
        inside = nodes.math("SUBTRACT", 1.0, fade)
    else:
        inside = nodes.math("SUBTRACT", 1.0, nodes.math("GREATER_THAN", off, edge))
    nodes.put(nodes.math("MULTIPLY", inside, front), glow.inputs["Strength"])
    if cone.focus == 0:
        return nodes.put(light, glow.inputs["Color"])
    near = nodes.math("POWER", nodes.math("ABSOLUTE", toward), cone.focus)
    channels = (nodes.math("MULTIPLY", nodes.math("ADD", nodes.math("MULTIPLY", near, 1 - t), t), v) for t, v in zip(cone.tint, light))
    nodes.put(nodes.join(*channels), glow.inputs["Color"])


def add_glowing(scene, prim, form, light, cone, place, group, gives_light):
    """A shape that glows on its front and is not there from behind, like Cycles' own lamps."""
    points, counts, corners = form
    data = bpy.data.meshes.new(prim.GetName())
    data.from_pydata(points.tolist(), [], np.split(corners, np.cumsum(counts)[:-1]))
    material = bpy.data.materials.new(prim.GetName())
    material.node_tree.nodes.clear()
    nodes = Nodes(material.node_tree)
    front = nodes.math("SUBTRACT", 1.0, nodes.add("NewGeometry").outputs["Backfacing"])
    glow = nodes.add("Emission")
    nodes.put(light, glow.inputs["Color"])
    nodes.put(front, glow.inputs["Strength"])
    if cone:
        aim(nodes, glow, cone, light, front)
    nodes.finish(nodes.blend(front, nodes.add("BsdfTransparent").outputs[0], glow.outputs[0]))
    material.cycles.emission_sampling = "FRONT" if gives_light else "NONE"
    data.materials.append(material)
    made = scene.objects.add(prim.GetName(), data, place, group)
    made.visible_shadow = False  # lights stand in nobody's way
    if gives_light:
        made.visible_camera = scene.lights_in_view
    else:
        made.visible_diffuse = made.visible_glossy = made.visible_transmission = made.visible_volume_scatter = False
    scene.objects.number(made, prim, place, "light", group)
    scene.materials.of_lights.append(Surface(material, front, "light"))


def rectangle(width, height):
    w, h = width / 2, height / 2
    return np.array([(-w, -h, 0), (-w, h, 0), (w, h, 0), (w, -h, 0)]), np.array([4]), np.arange(4)  # faces -Z


def disk(radius):
    turns = -2 * np.pi * np.arange(AROUND) / AROUND  # backward, so that it faces -Z
    points = np.stack([radius * np.cos(turns), radius * np.sin(turns), np.zeros(AROUND)], 1)
    return points, np.array([AROUND]), np.arange(AROUND)


def tube(radius, length):
    """The round side of a cylinder along X. Its ends give no light and are left open."""
    turns = 2 * np.pi * np.arange(AROUND) / AROUND
    rings = [np.stack([np.full(AROUND, x), radius * np.cos(turns), radius * np.sin(turns)], 1) for x in (-length / 2, length / 2)]
    here, after = np.arange(AROUND), (np.arange(AROUND) + 1) % AROUND
    faces = np.stack([here, after, after + AROUND, here + AROUND], 1)
    return np.concatenate(rings), np.full(AROUND, 4), faces.ravel()
