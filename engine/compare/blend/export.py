"""Observe Blender's own render dependency graph while the built-in exporter runs."""

from collections import Counter
import hashlib
import json
from pathlib import Path
import sys

import bpy
import numpy as np


def name(item):
    return item.name if item else None


def graph(tree):
    if not tree:
        return {}
    nodes = [n for n in tree.nodes if not n.mute]
    return {
        "types": Counter(n.bl_idname for n in nodes),
        "surface_targets": [n.target for n in nodes if n.type == "OUTPUT_MATERIAL" and n.inputs["Surface"].is_linked],
        "principled_colors": [list(n.inputs["Base Color"].default_value[:3]) for n in nodes
                              if n.type == "BSDF_PRINCIPLED" and not n.inputs["Base Color"].is_linked],
        "groups": [n.node_tree.name for n in nodes if getattr(n, "node_tree", None)],
        "images": [n.image.name for n in nodes if getattr(n, "image", None)],
        "mix_modes": {n.name: n.blend_type for n in nodes if n.type == "MIX" and hasattr(n, "blend_type")},
    }


def mesh(data):
    coords = np.empty((len(data.vertices), 3), dtype=np.float32)
    data.vertices.foreach_get("co", coords.ravel())
    return {
        "vertices": len(coords), "polygons": len(data.polygons),
        "local_extent": np.ptp(coords, axis=0).tolist() if len(coords) else None,
        "positions_sha256": hashlib.sha256(coords.tobytes()).hexdigest(),
        "custom_normals": data.has_custom_normals,
        "polygon_materials": Counter(p.material_index for p in data.polygons),
    }


def describe(obj):
    data = obj.data
    facts = {"type": obj.type, "hide_render": obj.hide_render, "camera_visible": obj.visible_camera,
             "shadow_visible": obj.visible_shadow, "materials": [name(m) for m in getattr(data, "materials", ())],
             "modifiers": [{"name": m.name, "group": name(getattr(m, "node_group", None)), "render": m.show_render}
                           for m in obj.modifiers]}
    if obj.type == "MESH":
        facts.update(mesh(data))
        if obj.name == "Pudding" and obj.is_evaluated:
            # The dependency graph also lists this instance under the emitter's
            # name. Read its actual geometry, not that of the emitter again.
            geometry = obj.evaluated_geometry()
            facts["references"] = [
                {"materials": [name(m) for m in ref.mesh.materials], **mesh(ref.mesh)}
                for ref in geometry.instance_references() if getattr(ref, "mesh", None)
            ]
    if obj.type == "CURVES":
        facts.update(strands=len(data.curves), points=len(data.points))
    return facts


def evaluation(depsgraph, job):
    """An EMPTY that instances a collection and the meshes inside it are different units."""
    counts, copies, flowers, lights = Counter(), Counter(), [], {}
    for instance in depsgraph.object_instances:
        obj = instance.object
        counts[("copy_" if instance.is_instance else "") + obj.type] += 1
        if instance.is_instance:
            copies[obj.name] += 1
            if job["id"] == "blend-flowers" and obj.type == "EMPTY":
                flowers.append([obj.name, *instance.matrix_world.translation])
        if obj.type == "LIGHT":
            lights[obj.name] = {"type": obj.data.type, "energy": obj.data.energy,
                                "camera_visible": obj.visible_camera, "shadow": obj.data.use_shadow}
    camera = depsgraph.scene_eval.camera
    return {
        "camera": {"position": list(camera.matrix_world.translation), "lens_mm": camera.data.lens,
                   "sensor_mm": camera.data.sensor_width} if camera else None,
        "counts": counts, "instances": copies, "flower_placements": flowers, "lights": lights,
        "objects": {o.name: describe(o) for o in depsgraph.objects if o.name in job["watch"]},
    }


def exists(path):
    if "<UDIM>" in path:
        return any(Path(path).parent.glob(Path(path).name.replace("<UDIM>", "[0-9]" * 4)))
    return Path(path).exists()


def inputs(scene, job):
    camera = scene.camera
    groups = bpy.data.node_groups
    files = set(bpy.utils.blend_paths(absolute=True))
    # A file can carry dormant, missing references. Keep them separate from load errors.
    images = [image for image in bpy.data.images if image.source in ("FILE", "SEQUENCE", "TILED")]
    return {
        "version": bpy.app.version_string, "build": bpy.app.build_hash.decode(),
        "scene": scene.name, "camera": name(camera), "layer": bpy.context.view_layer.name,
        "lens_mm": camera.data.lens if camera else None, "saved_frame": scene.frame_current,
        "range": [scene.frame_start, scene.frame_end], "engine": scene.render.engine,
        "resolution": [scene.render.resolution_x, scene.render.resolution_y],
        "libraries": [lib.filepath for lib in bpy.data.libraries],
        "missing_libraries": [lib.filepath for lib in bpy.data.libraries if lib.is_missing],
        "unresolved_file_references": sorted(p for p in files if p and not exists(p)),
        "images": len(images), "packed_images": sum(bool(i.packed_files) for i in images),
        "cache_files": [c.filepath for c in bpy.data.cache_files],
        "compositor": graph(scene.compositing_node_group),
        "objects": {n: describe(scene.objects[n]) for n in job["watch"] if n in scene.objects},
        "materials": {m.name: {**graph(m.node_tree), "display_color": list(m.diffuse_color)} for m in bpy.data.materials},
        "groups": {g.name: graph(g) for g in groups if g.type == "COMPOSITING" or g.name in
                   ("SH-gouache_shader", "GN-shadow_outline", "SH-paper-default", "brush_stroke_spikes")},
    }


def export(folder, job):
    scene = bpy.context.scene
    frames = job["frames"]
    motion = len(frames) > 1
    options = {
        "evaluation_mode": "RENDER", "export_animation": motion,
        "use_instancing": job["id"] in ("blend-flowers", "blend-classroom", "blend-charge"),
        "export_hair": True, "export_curves": True, "export_normals": True,
        "export_materials": True, "generate_materialx_network": True, "generate_preview_surface": True,
        "relative_paths": True, "export_textures_mode": "NEW", "overwrite_textures": True,
        "export_armatures": False, "export_shapekeys": False, "export_subdivision": "TESSELLATE",
        "author_blender_name": True, "check_existing": False,
    }
    facts = inputs(scene, job)
    facts.update(export_options=options, evaluation={}, playback=[], evaluation_errors=[])
    report = folder / "blender.json"

    def save():
        report.write_text(json.dumps(facts, indent=2))

    save()
    if scene.name != job["scene"] or name(scene.camera) != job["camera"]:
        raise ValueError("the published scene or its active camera changed")
    if motion:
        if frames[0] != scene.frame_start:
            raise ValueError("the simulation must start at the first frame")
        scene.frame_end = frames[-1]
        for frame in range(scene.frame_start, scene.frame_end + 1):
            scene.frame_set(frame)
            graph = bpy.context.evaluated_depsgraph_get()
            facts["playback"].append({"frame": frame, **mesh(graph.objects["Pudding"].data)})
    scene.frame_set(frames[0])
    save()

    def record(current, depsgraph):
        frame = current.frame_current
        if not depsgraph or depsgraph.mode != "RENDER" or frame in facts["evaluation"]:
            return
        try:
            facts["evaluation"][frame] = evaluation(depsgraph, job)
            save()
        except Exception as error:
            # Blender prints and swallows exceptions from handlers. Keep the failure.
            facts["evaluation_errors"].append(str(error))

    handlers = bpy.app.handlers
    handlers.depsgraph_update_post.append(record)
    handlers.frame_change_post.append(record)
    try:
        result = bpy.ops.wm.usd_export(filepath=str(folder / "scene.usdc"), **options)
    finally:
        handlers.depsgraph_update_post.remove(record)
        handlers.frame_change_post.remove(record)
        save()
    if result != {"FINISHED"}:
        raise RuntimeError(f"USD export returned {result}")
    if motion:
        # Control for Blender's warning about base geometry used as a prototype.
        # Keep it separate so even a failed control cannot replace the useful file.
        options = dict(options, use_instancing=True)
        result = bpy.ops.wm.usd_export(filepath=str(folder / "instanced.usdc"), **options)
        facts["instanced_control"] = {"options": options, "result": sorted(result)}
        save()
    if facts["evaluation_errors"] or not set(frames).issubset(facts["evaluation"]):
        raise RuntimeError("incomplete render evaluation, see blender.json")


if __name__ == "__main__":
    folder = Path(sys.argv[-1])
    export(folder, json.loads((folder / "job.json").read_text()))
