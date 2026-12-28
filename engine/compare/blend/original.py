"""Render the original file with the pinned Blender. Never save a blend file."""

import json
from pathlib import Path
import sys

import bpy
import numpy as np
import OpenEXR

sys.dont_write_bytecode = True
sys.path.insert(0, str(Path(__file__).resolve().parents[2]))
from compare.cycles import settings  # noqa: E402


# These are the groups in the published splash, in signal order. The taps
# share one render, including its noise, cryptomattes and depth pass.
OVERGROWN = {
    "CM-painterly_pass_merge": "passes",
    "CM-character_painterly": "character",
    "CM-eye_outline": "outline",
    "CM-painterly_defocus": "defocus",
    "Vignette": "vignette",
    "CM-overgrown_tone_mapping": "tone",
}


def taps(tree, folder, groups, masks):
    layers, = (node for node in tree.nodes if node.type == "R_LAYERS")
    sockets = {"raw": layers.outputs["Image"]}
    for name, label in groups.items():
        node, = (n for n in tree.nodes if n.type == "GROUP" and n.node_tree.name == name)
        sockets[label], = (out for out in node.outputs if out.is_linked)
    if masks:
        bpy.context.view_layer.use_pass_cryptomatte_object = True
    for label, names in masks.items():
        matte = tree.nodes.new("CompositorNodeCryptomatteV2")
        matte.matte_id = ",".join(names)
        sockets[label] = matte.outputs["Matte"]
    output = tree.nodes.new("CompositorNodeOutputFile")
    output.directory, output.file_name = str(folder), "stages"
    output.format.media_type = "MULTI_LAYER_IMAGE"
    output.format.file_format = "OPEN_EXR_MULTILAYER"
    output.format.color_depth = "32"
    output.save_as_render = False
    for label, socket in sockets.items():
        output.file_output_items.new("RGBA", label)
        tree.links.new(socket, output.inputs[label])


def separate(folder, masks):
    """Write plain linear R,G,B like n3-compare, and measure the change at each tap."""
    previous, changes = None, {}
    with OpenEXR.File(str(folder / "stages.exr"), separate_channels=True) as file:
        for part in file.parts:
            name = part.name()
            channels = {c: part.channels[f"{name}.{c}"].pixels for c in "RGB"}
            with OpenEXR.File({}, channels.copy()) as image:
                image.write(str(folder / f"{name}.exr"))
            if name in masks:
                continue
            here = np.stack(list(channels.values()), -1)
            if previous is not None:
                changes[name] = float(np.mean(np.abs(here - previous)))
            previous = here
    return changes


def draw(folder, job):
    scene = bpy.context.scene
    scene.frame_set(job["frames"][0])
    if scene.name != job["scene"] or scene.camera.name != job["camera"]:
        raise ValueError("the scene or active camera changed")
    render = scene.render
    # No paths from a downloaded compositor may receive output.
    for tree in bpy.data.node_groups:
        for node in tree.nodes:
            if node.type == "OUTPUT_FILE":
                node.mute = True
    render.resolution_x, render.resolution_y = job["size"]
    render.resolution_percentage = 100
    render.compositor_device = "CPU"
    scene.cycles.device = "CPU"
    if job["three_way"]:
        settings.fair(job["samples"], 0, job["bounces"], "blackman-harris")
        render.use_compositing = render.use_sequencer = False
        for layer in scene.view_layers:
            layer.cycles.use_denoising = False
    if job["id"] in ("blend-flowers", "blend-fur", "blend-charge"):
        render.use_compositing = render.use_sequencer = False
        if render.engine == "CYCLES":
            scene.cycles.samples = job["samples"]
        elif render.engine == "BLENDER_EEVEE":
            scene.eevee.taa_render_samples = job["samples"]
    groups = OVERGROWN if job["id"] == "blend-overgrown" else {}
    masks = {}
    if job["id"] == "blend-dogwalk":
        for who, prefixes in {"pinda": ("GEO-pinda-",), "snowman": ("GEO-snowman-", "GEO-snoman-")}.items():
            masks[who] = [o.name for o in scene.objects if o.type == "MESH" and o.name.startswith(prefixes)]
    if render.use_compositing:
        taps(scene.compositing_node_group, folder, groups, masks)
    render.image_settings.media_type = "IMAGE"
    render.image_settings.file_format = "OPEN_EXR"
    render.image_settings.color_depth = "32"
    render.filepath = str(folder / "original.exr")
    facts = {
        "engine": render.engine, "scene": scene.name, "frame": scene.frame_current,
        "camera": scene.camera.name, "size": job["size"], "compositor": render.use_compositing,
        "view": scene.view_settings.view_transform, "look": scene.view_settings.look,
        "exposure": scene.view_settings.exposure, "groups": groups, "masks": masks,
    }
    if render.engine == "CYCLES":
        facts.update(samples=scene.cycles.samples, adaptive=scene.cycles.use_adaptive_sampling,
                     denoise=scene.cycles.use_denoising, bounces=scene.cycles.max_bounces)
    if render.engine == "BLENDER_EEVEE":
        facts["taa_samples"] = scene.eevee.taa_render_samples
    report = folder / "original.json"
    report.write_text(json.dumps(facts, indent=2))
    if bpy.ops.render.render(write_still=True) != {"FINISHED"}:
        raise RuntimeError("Blender cancelled the render")
    if not job["three_way"]:
        # Keep the actual display treatment as well as the linear EXR.
        render.image_settings.file_format = "PNG"
        bpy.data.images["Render Result"].save_render(str(folder / "finished.png"), scene=scene)
    if render.use_compositing:
        facts["mean_absolute_linear_change"] = separate(folder, masks)
    report.write_text(json.dumps(facts, indent=2))


if __name__ == "__main__":
    folder = Path(sys.argv[-1])
    draw(folder, json.loads((folder / "job.json").read_text()))
