"""Draws one USD scene with Cycles. Runs inside Blender:

    Blender -b --factory-startup --disable-autoexec -t 2 --python-exit-code 1 -P draw.py -- request.json folder

The request holds "scene", "frame", "camera", "size", "samples", "seed", "look" ("fair",
"artist" or "draft"), "bounces" (for the fair look), "filter" ("blackman-harris" or "box")
and "lights_in_view". The folder gets `picture.exr` and `picture.json`; see `output.py`.
"""

import json
from pathlib import Path
import sys
import time

import bpy

sys.dont_write_bytecode = True  # nothing may appear between the sources
# Blender has a module of its own that is called `cycles`, so this package is reached through its parent.
sys.path.insert(0, str(Path(__file__).resolve().parents[2]))

from compare.cycles import camera, output, settings  # noqa: E402
from compare.cycles.reading import Scene  # noqa: E402


def draw(request, folder):
    clock = [time.monotonic()]
    bpy.ops.wm.read_factory_settings(use_empty=True)
    if request["look"] == "fair":
        settings.fair(request["samples"], request["seed"], request["bounces"], request["filter"])
    elif request["look"] == "artist":
        settings.artist(request["samples"], request["seed"], request["filter"])
    else:
        settings.draft(request["samples"])
    scene = Scene(request["scene"], request["frame"], request["lights_in_view"])
    scene.read()
    exposure = camera.add(scene, scene.stage.GetPrimAtPath(request["camera"]), request["size"])
    clock.append(time.monotonic())
    light = output.draw_light(folder)
    clock.append(time.monotonic())
    shown, distance, found = output.draw_numbers(scene, folder)
    clock.append(time.monotonic())
    facts = {
        "blender": bpy.app.version_string,
        "exposure": exposure,
        "objects": [{"path": path, "kind": kind} for path, kind in found],
        "notes": [{"text": text, "paths": paths} for text, paths in scene.notes.items()],
        "seconds": {name: round(b - a, 2) for name, a, b in zip(("reading", "drawing", "numbering"), clock, clock[1:])},
    }
    # UsdGeomCamera: "Renderers should simply multiply the brightness of the image by the exposure scale."
    output.write(folder, light * exposure, shown, distance, facts)


if __name__ == "__main__":
    request, folder = sys.argv[sys.argv.index("--") + 1 :]
    draw(json.loads(Path(request).read_text()), folder)
