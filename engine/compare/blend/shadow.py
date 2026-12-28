"""An isolated shadow-ray control. No changes are saved back to the scene."""

import json
from pathlib import Path
import sys

import bpy
import numpy as np
import OpenEXR


def shadow(folder, job):
    scene = bpy.context.scene
    scene.frame_set(job["frames"][0])
    brush = scene.objects["LGT-shadow_outline"]
    if not brush.visible_shadow or scene.camera.name != job["camera"]:
        raise ValueError("the brush shadow or camera changed")
    render = scene.render
    render.engine = "CYCLES"
    render.use_compositing = render.use_sequencer = False
    render.resolution_x, render.resolution_y = 640, 320
    render.resolution_percentage = 100
    render.image_settings.media_type = "IMAGE"
    render.image_settings.file_format = "OPEN_EXR"
    render.image_settings.color_depth = "32"
    cycles = scene.cycles
    cycles.device, cycles.samples, cycles.seed = "CPU", 32, 0
    cycles.use_adaptive_sampling = cycles.use_denoising = cycles.use_animated_seed = False
    for layer in scene.view_layers:
        layer.cycles.use_denoising = False
    for enabled in (True, False):
        brush.visible_shadow = enabled
        render.filepath = str(folder / ("caster.exr" if enabled else "disabled.exr"))
        if bpy.ops.render.render(write_still=True) != {"FINISHED"}:
            raise RuntimeError("Blender cancelled the control render")
    with OpenEXR.File(str(folder / "caster.exr")) as on, OpenEXR.File(str(folder / "disabled.exr")) as off:
        delta = off.channels()["RGB"].pixels - on.channels()["RGB"].pixels
        with OpenEXR.File({}, {"RGB": np.abs(delta)}) as image:
            image.write(str(folder / "difference.exr"))
        results = {
            "object": brush.name, "toggle": "visible_shadow", "samples": cycles.samples, "seed": cycles.seed,
            "size": [render.resolution_x, render.resolution_y], "compositing": False, "denoise": False,
            "mean_absolute_rgb_change": float(np.mean(np.abs(delta))),
            "mean_rgb_without_minus_with": np.mean(delta, axis=(0, 1)).tolist(),
        }
        (folder / "shadow.json").write_text(json.dumps(results, indent=2))


if __name__ == "__main__":
    folder = Path(sys.argv[-1])
    shadow(folder, json.loads((folder / "job.json").read_text()))
