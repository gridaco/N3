"""Condense the stage inventories without inferring causes from pixel differences."""

from collections import Counter
import json
import re

from .findings import study


def read(folder, name):
    path = folder / f"{name}.json"
    if path.is_file():
        return json.loads(path.read_text())
    return {}


def first_geometry_change(source, evaluated, exported, imported):
    """A hidden guide is different from an omitted object or an unsupported prim."""
    if not evaluated:
        return "source evaluation" if source else "unresolved"
    if not exported:
        return "USD export"
    if not imported:
        return "N3 import"
    return None


def trace(name, frame, blender, evaluated, usd, scene, picture):
    source = blender.get("objects", {}).get(name)
    obj = evaluated.get("objects", {}).get(name)
    prims = usd.get("subjects", {}).get(name, {})
    result = {"source": source, "evaluated": obj, "paths": {}}
    for path, geometry in prims.items():
        material = geometry["material"]
        binding = usd["materials"].get(material, {})
        surface = scene.get("surfaces", {}).get(path)
        diagnostics = scene.get("diagnostics", {})
        drawn = scene.get("material_shaders", {})
        shader = drawn.get(material)
        selected = {"shader": shader, "surface": surface, "geometry_notes": diagnostics.get(path, []),
                    "material_notes": diagnostics.get(material, [])}
        if picture:
            selected["center_hits"] = picture["visible_pixels"].get(path, 0)
        if scene and not surface:
            selected["first_change"] = "N3 import"
        elif surface and material in drawn and (not shader or shader != binding.get("outputs", {}).get("mtlx", shader)):
            selected["first_change"] = "N3 shading"
        points = geometry.get("frames", {}).get(str(frame), {})
        if obj and "positions_sha256" in obj and points:
            selected["same_local_points_at_export"] = obj["positions_sha256"] == points["positions_sha256"]
        result["paths"][path] = {"usd": geometry, "binding": binding, "n3": selected}
    if evaluated and usd and scene:
        result["first_geometry_change"] = first_geometry_change(
            source, obj, prims, any(p["n3"]["surface"] for p in result["paths"].values()))
    return result


def warnings(folder):
    path = folder / "export.log"
    text = path.read_text(errors="replace") if path.is_file() else ""
    return {
        "invalid_driver_messages": text.count("Invalid driver on"),
        "driver_division_by_zero": text.count("Division by Zero in Driver"),
        "restricted_expressions": sorted(set(re.findall(r"restricted access disallows name '([^']+)'", text))),
        "skipped_scripts": sorted(set(re.findall(r"scripts disabled .*?, skipping '([^']+)'", text))),
        "unsupported_nodes": sorted(set(re.findall(r"WARNING Unsupported node: ([^\n]+)", text))),
        "prototype_warnings": text.count("objects used as prototypes"),
    }


def lights(evaluated, usd, scene, picture):
    sources = evaluated.get("lights", {})
    paths = scene.get("lights", [])
    hits = picture.get("visible_pixels", {})
    examples = {}
    for path, data in usd.get("lights", {}).items():
        source = sources.get(data["name"], {})
        if path in paths and hits.get(path) and source.get("camera_visible") is False:
            examples[path] = {"blender": source, "usd": data, "n3_center_hits": hits[path]}
    counts = evaluated.get("counts", {})
    return {
        "evaluated_including_copies": counts.get("LIGHT", 0) + counts.get("copy_LIGHT", 0),
        "usd_by_type": Counter(item["type"] for item in usd.get("lights", {}).values()),
        "n3_lights": len(paths), "n3_domes": len(scene.get("skies", [])),
        "hidden_from_blender_camera_visible_in_n3": examples,
    }


def inspect(folder, report):
    job = report["input"]
    frames = job["frames"]
    frame = frames[0]
    blender = read(folder, "blender")
    evaluated = blender.get("evaluation", {}).get(str(frame), {})
    usd = read(folder, "usd")
    scene = read(folder, f"read-{frame}")
    picture = read(folder, f"picture-{frame}")
    original = read(folder, "original")
    camera = usd.get("camera")
    report["artifacts"] = sorted(p.name for p in folder.iterdir() if p.suffix in (".png", ".json", ".log"))
    report["source"] = {k: blender.get(k) for k in (
        "version", "build", "scene", "camera", "range", "saved_frame", "resolution", "engine", "layer",
        "images", "packed_images", "missing_libraries", "unresolved_file_references", "cache_files",
        "evaluation_errors", "export_options")}
    report["source"].update(libraries=len(blender.get("libraries", [])), warnings=warnings(folder),
                            render_evaluation=evaluated.get("counts"), original=original)
    report["usd"] = {k: usd.get(k) for k in (
        "version", "up", "meters_per_unit", "types", "time_range", "usdc_bytes", "texture_bytes",
        "resolved_assets", "unresolved_assets", "outside_export")}
    export = [folder / "scene.usdc"]
    for subdir in ("textures", "volumes"):
        export.extend((folder / subdir).rglob("*"))
    report["usd"]["total_export_bytes"] = sum(p.stat().st_size for p in export if p.is_file())
    report["framing"] = {
        "blender": evaluated.get("camera"), "path": camera, "usd": usd.get("cameras", {}).get(camera),
        "n3": scene.get("cameras", {}).get(camera), "drawn_camera": picture.get("camera"),
    }
    if evaluated and usd and scene and picture:
        report["lights"] = lights(evaluated, usd, scene, picture)
    diagnostics = scene.get("diagnostics", {})
    report["n3"] = {
        "objects": scene.get("objects"), "shapes": scene.get("shapes"),
        "materials": Counter(name or "no supported surface" for name in scene.get("material_shaders", {}).values()),
        "diagnostic_paths": len(diagnostics),
        "draw_seconds": picture.get("draw_seconds"),
        "first_rgb_seconds": picture.get("elapsed_through_rgb_readback_seconds"),
    }
    report["subjects"] = {name: trace(name, frame, blender, evaluated, usd, scene, picture) for name in job["watch"]}
    report["measurements"] = read(folder, "measurements")
    report["findings"] = []
    gaps = []
    for label, text in (("unsupported BasisCurves", "basis curves are left out"), ("unsupported ND_surface", "`ND_surface`"),
                        ("USD reference cycles", "Cycle detected"), ("height to normal", "ND_heighttonormal")):
        if any(text in note for notes in diagnostics.values() for note in notes):
            gaps.append(label)
    if report.get("lights", {}).get("hidden_from_blender_camera_visible_in_n3"):
        gaps.append("camera-hidden lamps visible")
    report["gaps"] = gaps
    if not (evaluated and usd and scene):
        report["findings"].append({"stage": "unresolved", "reason": "missing inventory, see errors and step logs"})
        return
    study(folder, report, blender, evaluated, usd, scene, read)
