"""Dome lights: light from everywhere, plain or from a picture of the sky."""

import math

import bpy
from mathutils import Matrix
from pxr import UsdGeom

from . import rules
from .materials import load_picture
from .nodes import Nodes


def add(scene, prim, light, place):
    """Add a sky to the world. Several skies add up."""
    world = bpy.context.scene.world
    if world is None:
        world = bpy.context.scene.world = bpy.data.worlds.new("sky")
        world.node_tree.nodes.clear()
        world.node_tree.nodes.new("ShaderNodeOutputWorld")
        world.cycles.sampling_method = "AUTOMATIC"
    nodes = Nodes(world.node_tree)
    sky = nodes.add("Background")
    asset = scene.value(prim, "inputs:texture:file")
    if asset and asset.path:
        picture = sky_picture(scene, prim, asset, place, nodes)
        light = nodes.vector("MULTIPLY", picture, light) if picture else (0, 0, 0)
    nodes.put(light, sky.inputs["Color"])
    output = next(node for node in world.node_tree.nodes if node.type == "OUTPUT_WORLD")
    surface = sky.outputs[0]
    if output.inputs["Surface"].links:
        both = nodes.add("AddShader")
        nodes.put(output.inputs["Surface"].links[0].from_socket, both.inputs[0])
        nodes.put(surface, both.inputs[1])
        surface = both.outputs[0]
    nodes.put(surface, output.inputs["Surface"])


def sky_picture(scene, prim, asset, place, nodes):
    if scene.value(prim, "inputs:texture:format", "automatic") not in ("automatic", "latlong"):
        scene.note("A sky picture that is not a latitude and longitude map is left out.", prim)
        return None
    space = prim.GetAttribute("inputs:texture:file").GetColorSpace() or "auto"
    image = load_picture(scene, prim, asset, space)
    if image is None:
        return None
    if prim.GetTypeName() == "DomeLight_1" and pole(scene, prim) == UsdGeom.Tokens.z:
        place = place @ Matrix.Rotation(math.pi / 2, 4, "X")  # the picture's top moves from +Y to +Z
    # From a direction in the world to one in the space of the light, and from there to the axes Blender looks up.
    lookup = Matrix(rules.SKY_LOOKUP) @ place.to_3x3().normalized().inverted()
    direction = nodes.add("TexCoord").outputs["Generated"]
    turned = nodes.join(*(nodes.vector("DOT_PRODUCT", direction, tuple(row)) for row in lookup))
    picture = nodes.add("TexEnvironment", image=image)
    nodes.put(turned, picture.inputs["Vector"])
    return picture.outputs["Color"]


def pole(scene, prim):
    axis = scene.value(prim, "poleAxis", "scene")
    return UsdGeom.GetStageUpAxis(scene.stage) if axis == "scene" else axis
