"""Draws the picture and writes it down with everything a comparison needs.

`picture.exr` holds red, green and blue as linear light in nits, already multiplied with
the camera's exposure, the object each pixel shows as a number, and how far away it is.
`picture.json` says which object a number stands for, what was not drawn as the scene
asks, and how the picture was made.
"""

import json
import os

import bpy
import numpy as np
import OpenEXR

from . import objects, settings


def draw_light(folder):
    """The picture itself, as an array of rows of red, green and blue."""
    channels = render(os.path.join(folder, "light.exr"))
    return np.stack([channels[f"ViewLayer.Combined.{c}"] for c in "RGB"], -1)


def draw_numbers(scene, folder):
    """Which object every pixel shows, and how far away it is. Rewrites all materials, so it comes last."""
    flat = bpy.context.scene.camera.data.type == "ORTHO"
    for surface in scene.materials.all():
        objects.write_numbers(surface, "View Z Depth" if flat else "View Distance")
    layer = bpy.context.view_layer
    for name, kind in objects.WRITTEN:
        written = layer.aovs.add()
        written.name, written.type = name, kind
    settings.numbers()
    channels = render(os.path.join(folder, "numbers.exr"))
    numbers = np.rint(channels["ViewLayer.number.X"]).astype("i4")
    marks = np.stack([channels[f"ViewLayer.{name}.{c}"] for name in ("origin", "axis_x", "axis_y") for c in "RGB"], -1)
    shown, found = scene.objects.tell(numbers, marks)
    distance = np.where(shown > 0, channels["ViewLayer.distance.X"], np.float32(np.inf))
    return shown, distance.astype("f4"), found


def render(path):
    """Draw and read back all channels. The file is only a way out of Blender and is removed."""
    scene = bpy.context.scene
    scene.render.film_transparent = False
    image = scene.render.image_settings
    image.media_type = "MULTI_LAYER_IMAGE"
    image.file_format, image.color_depth, image.exr_codec = "OPEN_EXR_MULTILAYER", "32", "NONE"
    scene.render.filepath = path
    bpy.ops.render.render(write_still=True)
    with OpenEXR.File(path, separate_channels=True) as file:
        channels = {name: channel.pixels.copy() for part in file.parts for name, channel in part.channels.items()}
    os.remove(path)
    return channels


def write(folder, light, shown, distance, facts):
    header = {"compression": OpenEXR.ZIP_COMPRESSION, "type": OpenEXR.scanlineimage}
    channels = {c: np.ascontiguousarray(light[..., i]) for i, c in enumerate("RGB")}
    channels |= {"object": shown, "distance": distance}
    with OpenEXR.File(header, channels) as file:
        file.write(os.path.join(folder, "picture.exr"))
    with open(os.path.join(folder, "picture.json"), "w") as file:
        json.dump(facts, file, indent=1)
