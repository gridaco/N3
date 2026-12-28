"""Build a small source scene in the cache. Only this new file is ever saved."""

import json
import math
from pathlib import Path
import sys

import bpy
from mathutils import Vector


def finish(name, color, roughness=0.45, metal=0.0, bevel=0.0, tiles=False):
    obj = bpy.context.object
    obj.name = obj.data.name = name
    material = bpy.data.materials.new(name + "Paint")
    material.use_nodes = True
    settings = material.node_tree.nodes["Principled BSDF"].inputs
    settings["Base Color"].default_value = (*color, 1)
    settings["Roughness"].default_value = roughness
    settings["Metallic"].default_value = metal
    obj.data.materials.append(material)
    if tiles:
        # Packed in the .blend. The USD must point to a real exported texture.
        image = bpy.data.images.new("Tiles.png", 96, 96)
        colors = [(0.84, 0.82, 0.74, 1), (0.54, 0.63, 0.64, 1)]
        image.pixels[:] = [c for y in range(96) for x in range(96) for c in colors[(x // 4 + y // 4) % 2]]
        image.filepath_raw = "//Tiles.png"
        image.pack()
        nodes = material.node_tree.nodes
        texture = nodes.new("ShaderNodeTexImage")
        texture.image = image
        material.node_tree.links.new(texture.outputs["Color"], settings["Base Color"])
    if bevel:
        modifier = obj.modifiers.new("Bevel", "BEVEL")
        modifier.width, modifier.segments = bevel, 5
    else:
        bpy.ops.object.shade_smooth()


def change_outputs():
    # Two independent changes. Neither alters what Cycles sees in the .blend.
    ring = bpy.data.materials["RingPaint"].node_tree
    ring.nodes["Material Output"].target = "CYCLES"
    other = ring.nodes.new("ShaderNodeOutputMaterial")
    other.target = "EEVEE"
    ring.links.new(ring.nodes["Principled BSDF"].outputs[0], other.inputs["Surface"])

    block = bpy.data.objects["Block"].data
    paint = block.materials[0]
    block.materials[0] = bpy.data.materials["BallPaint"]
    block.materials.append(bpy.data.materials["CopperPaint"])
    block.materials.append(paint)
    for face in block.polygons:
        face.material_index = 2


def build(folder, variant):
    bpy.ops.wm.read_factory_settings(use_empty=True)
    scene = bpy.context.scene
    scene.name = "Still life"
    scene.world = bpy.data.worlds.new("Studio")
    scene.world.use_nodes = True
    sky = scene.world.node_tree.nodes["Background"]
    sky.inputs["Color"].default_value = (1, 1, 1, 1)
    sky.inputs["Strength"].default_value = 0.24
    bpy.ops.mesh.primitive_plane_add(size=100)
    finish("Floor", (0.39, 0.42, 0.45))
    bpy.ops.mesh.primitive_cylinder_add(vertices=96, radius=1.32, depth=0.24, location=(-0.92, 0.15, 0.12))
    finish("Plinth", (0.79, 0.35, 0.15), bevel=0.05)
    bpy.ops.mesh.primitive_torus_add(major_radius=0.82, minor_radius=0.26, major_segments=128, minor_segments=48,
                                    location=(-0.9, 0.15, 1.32), rotation=(math.pi/2, 0, 0.1))
    finish("Ring", (0.018, 0.26, 0.32), 0.25)
    bpy.ops.mesh.primitive_cube_add(size=1.25, location=(1, 0.52, 0.625))
    finish("Block", (0.80, 0.69, 0.54), bevel=0.055, tiles=variant == "control-tiles")
    bpy.ops.mesh.primitive_uv_sphere_add(segments=96, ring_count=48, radius=0.52, location=(1, 0.52, 1.77))
    finish("Copper", (0.93, 0.47, 0.23), 0.22, 1.0)
    bpy.ops.mesh.primitive_uv_sphere_add(segments=96, ring_count=48, radius=0.41, location=(0.69, -0.95, 0.41))
    finish("Ball", (0.72, 0.056, 0.027), 0.33)

    if variant == "control-materials":
        change_outputs()

    bpy.ops.object.light_add(type="AREA", location=(-3, -4, 6))
    lamp = bpy.context.object
    lamp.name = lamp.data.name = "Softbox"
    lamp.rotation_euler = (-lamp.location).to_track_quat("-Z", "Y").to_euler()
    lamp.data.energy, lamp.data.shape, lamp.data.size = 600, "SQUARE", 3.5
    bpy.ops.object.camera_add(location=(3.8, -7.4, 3.7))
    camera = scene.camera = bpy.context.object
    camera.name = camera.data.name = "Camera"
    camera.data.lens = 54
    camera.rotation_euler = (Vector((0, 0, 1.07)) - camera.location).to_track_quat("-Z", "Y").to_euler()
    scene.render.resolution_x, scene.render.resolution_y = 640, 360
    scene.render.engine = "CYCLES"
    scene.frame_set(1)
    bpy.ops.wm.save_as_mainfile(filepath=str(folder / "control.blend"), check_existing=False)


if __name__ == "__main__":
    folder = Path(sys.argv[-1])
    build(folder, json.loads((folder / "job.json").read_text())["id"])
