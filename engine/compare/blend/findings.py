"""Checks unique to the seven pinned files. Every finding needs measured evidence."""

from collections import Counter
import re


def flowers(evaluated, usd, scene):
    # A nested collection contributes another empty at the same flower.
    # Match only the objects named by the instancer's actual prototype references.
    placements = Counter(item[0] for item in evaluated["flower_placements"])
    plants = {re.sub(r"\W", "_", name): name for name in placements}
    checks = {}
    for path, instancer in usd["point_instancers"].items():
        rows = {}
        for proto in instancer["prototypes"]:
            for ref in proto["references"]:
                key = ref.rsplit("/", 1)[-1].rsplit("_", 1)[0]
                if key in plants:
                    name = plants[key]
                    rows[name] = {"evaluated": placements[name], **proto}
        surface = scene["surfaces"].get(path, {})
        checks[path] = {
            "plants": rows, "lengths": instancer["lengths"],
            "evaluated": sum(r["evaluated"] for r in rows.values()),
            "without_position": sum(r["without_position"] for r in rows.values()),
            "positioned": sum(r["positioned"] for r in rows.values()),
            "n3": surface, "usd_meshes_outside_prototypes": usd["types"].get("Mesh", 0),
            "diagnostics": {p: notes for p, notes in scene["diagnostics"].items() if p.startswith(path + "[")},
        }
    return checks


def motion(folder, job, blender, usd, read):
    samples = {}
    for frame in job["frames"]:
        obj = blender["evaluation"][str(frame)]["objects"]["Pudding"]
        scene = read(folder, f"read-{frame}")
        picture = read(folder, f"picture-{frame}")
        meshes = {}
        for path, geom in usd["subjects"].get("Pudding", {}).items():
            points = geom["frames"].get(str(frame), {})
            surface = scene.get("surfaces", {}).get(path, {})
            meshes[path] = {
                "usd_points": points.get("points"), "same_as_evaluated": points.get("positions_sha256") == obj["positions_sha256"],
                "n3_points": surface.get("points"), "n3_triangles": surface.get("triangles"),
                "n3_center_hits": picture.get("visible_pixels", {}).get(path),
            }
        samples[frame] = {"evaluated": obj["vertices"], "references": obj["references"], "meshes": meshes}
    return samples


def study(folder, report, blender, evaluated, usd, scene, read):
    job = report["input"]
    name = job["id"]
    subjects = report["subjects"]
    graphs = blender["groups"]

    def find(stage, reason, **facts):
        report["findings"].append({"stage": stage, "reason": reason, **facts})

    def paths(who):
        return subjects[who]["paths"].values()

    if report["source"]["warnings"]["restricted_expressions"]:
        find("source evaluation", "Restricted drivers ran with automatic scripts disabled. The production evaluation may differ.")
    if "camera-hidden lamps visible" in report["gaps"]:
        find("USD export", "Blender camera visibility is absent on these exported light shapes. See lights for N3 first hits.")
    if job["three_way"]:
        notes = read(folder, "reference").get("notes", [])
        if notes:
            find("reference translation", "B includes the Cycles comparison translator's own omissions.",
                 diagnostics=[{"message": n["text"], "paths": len(n["paths"]), "example": n["paths"][0]}
                              for n in notes if n["paths"]])
    if job.get("generated_by"):
        check_control(report, usd)
    if name in ("control-materials", "blend-overgrown"):
        check_outputs(subjects, blender, usd, find)
    if name == "blend-classroom":
        if any("Sky Texture" in node for node in report["source"]["warnings"]["unsupported_nodes"]):
            find("USD export", "Blender reports an unsupported Sky Texture. Check windows and dayLight_portal.")
        for path, window in subjects["windows"]["paths"].items():
            opacity = window["binding"].get("constant_opacity", {}).get("mtlx")
            hits = window["n3"].get("center_hits")
            if opacity == 0 and hits:
                find("N3 shading", "The window has zero MaterialX opacity but still intercepts camera rays.",
                     path=path, material=window["usd"]["material"], shader=window["n3"]["shader"], center_hits=hits)
        if any(p["n3"]["material_notes"] for p in paths("windows")):
            find("N3 shading", "The window material has a surface diagnostic. Check the selected shader on blackBoard as a control.")
        find("unresolved", "The individual contributions of light, material and geometry changes to brightness are not isolated.")
    elif name == "blend-flowers":
        report["placements"] = flowers(evaluated, usd, scene)
        for path, row in report["placements"].items():
            if row["without_position"]:
                find("USD export", "Flower prototype indices have no corresponding positions. Compare evaluated placements in #16.",
                     path=path, count=row["without_position"])
            if not row["plants"]:
                find("unresolved", "No flower prototype names matched. Inspect realized mesh paths.", path=path)
    elif name == "blend-fur":
        for p in paths("Fur - Highland Cattle"):
            strands = p["usd"]["strands"]
            if not strands:
                continue
            color = p["binding"].get("constant_colors", {}).get("mtlx")
            if color == [1., 0., 1.]:
                find("USD export", "The emitted MaterialX base color is constant magenta. The strand geometry and its shading are separate checks.",
                     color=color, material=p["usd"]["material"], shader=p["n3"]["shader"])
            surface = p["n3"]["surface"] or {}
            if surface.get("curves") != strands:
                find("N3 import", "The drawable does not have the authored strand count.",
                     strands=strands, drawn=surface.get("curves"))
            elif not p["n3"].get("center_hits"):
                find("N3 visibility", "The strands are present but no pixel center sees them.", strands=strands)
    elif name == "blend-pudding":
        report["sequential_frames"] = [step["frame"] for step in blender["playback"]]
        report["playback"] = motion(folder, job, blender, usd, read)
        control = usd.get("instanced_control_types")
        if control and not control.get("Mesh"):
            find("USD export", "The instanced control contains no meshes. Playback uses instancing off.", types=control)
        for frame, sample in report["playback"].items():
            if (sample["references"] and len(sample["meshes"]) > 1
                    and all(m["same_as_evaluated"] for m in sample["meshes"].values())):
                find("USD export", "The extra mesh repeats the pudding points instead of the Plate reference.", frame=frame)
    elif name == "blend-overgrown":
        if camera := read(folder, "camera-only"):
            report["lights"]["camera_control"] = camera
        study_splash(folder, subjects, blender, read, find)
    elif name == "blend-dogwalk":
        report["silhouettes"] = {who: read(folder, f"{who}-overlap") for who in ("pinda", "snowman")}
        paper = graphs["SH-paper-default"]
        for who in ("GEO-pinda-head", "GEO-snoman-head.001"):
            for p in paths(who):
                for node, inputs in p["binding"].get("color_mixes", {}).items():
                    if ("Mix_002" in node and paper["mix_modes"].get("Mix.002") == "MULTIPLY"
                            and inputs.get("fg") == "(1, 1, 1)" and inputs.get("mix") == "1.0"):
                        find("USD export", "SH-paper-default multiplies by white. ND_mix_color3 selects white instead.",
                             object=who, node=node, inputs=inputs)
        find("compositing", "Compare raw and composited before attributing glare, lens or color changes.", graph=blender["compositor"])
    elif name == "blend-charge":
        if any(p["n3"]["material_notes"] for p in paths("GEO-einar_head")):
            find("N3 shading", "Check einar_skin's reference to albedo against the shader actually selected on the head.")
        find("unresolved", "EEVEE and N3 use different lighting. Asset resolution alone cannot explain the picture.")


def study_splash(folder, subjects, blender, read, find):
    def parts(name):
        return subjects[name]["paths"].values()

    guide = subjects["GEO-hhog-fur_spikes-test1"]
    if guide["source"]["hide_render"] and not guide["evaluated"]:
        find("source evaluation", "The brush_stroke_spikes curve example is hidden from render. Inspect the visible fur meshes separately. See #14.")
    for p in parts("GEO-hhog-fur_body"):
        if p["n3"]["surface"] and not p["n3"]["shader"]:
            find("N3 shading", "Body fur is mesh before export. The material has no supported surface.", binding=p["usd"]["material"])
    groups = blender["groups"]
    for p in parts("GEO-bridge-cap_stones.002"):
        mixes = p["binding"].get("color_mixes", {})
        modes = groups["SH-gouache_shader"]["mix_modes"]
        if "SOFT_LIGHT" in modes.values() and any(x.get("fg") == "(0.5, 0.5, 0.5)" for x in mixes.values()):
            find("USD export", "The gouache group's soft-light mixes became ND_mix_color3 with constant grey foregrounds.",
                 modes=modes, material=p["usd"]["material"])
    brush = blender["materials"]["shadow_brush"]
    for p in parts("LGT-shadow_outline"):
        if brush["types"].get("ShaderNodeLightPath") and p["n3"]["shader"] == "UsdPreviewSurface":
            find("N3 shading", "shadow_brush falls back to Preview Surface. Its Blender Light Path branches cannot run there.",
                 source=brush, control=read(folder, "shadow"))
            break
    if (folder / "tone.exr").is_file():
        find("compositing", "Compare adjacent columns of each crop. Pass merge includes denoising and filtering.",
             pass_filters=groups["CM-painterly_pass_merge"]["groups"].count("CM-kuwahara_pass"),
             character_filters=groups["CM-character_painterly"]["types"].get("CompositorNodeKuwahara", 0))


def check_outputs(subjects, blender, usd, find):
    """Compare slot names before sanitization. A magenta constant alone proves no error."""
    for who, subject in subjects.items():
        obj = subject["evaluated"]
        if not obj:
            continue
        for path, row in subject["paths"].items():
            binding = row["binding"]
            name = binding.get("blender_name")
            used = obj.get("polygon_materials", {})
            if name and len(used) == 1 and not row["usd"]["subsets"]:
                index = int(next(iter(used)))
                if index < len(obj["materials"]) and (wanted := obj["materials"][index]) and wanted != name:
                    find("USD export", "Every evaluated face uses a different slot from the sole USD binding.",
                         object=who, path=path, index=index, source=wanted, usd=row["usd"]["material"], bound=name)
    special = {}
    for path, material in usd["materials"].items():
        source = blender["materials"].get(material["blender_name"], {})
        targets = source.get("surface_targets", [])
        colors = material["constant_colors"]
        if targets and "ALL" not in targets and colors.get("mtlx") == [1, 0, 1]:
            special[path] = {"source": source, "exported_colors": colors}
    if special:
        find("USD export", "Only renderer-specific outputs are connected. Blender wrote magenta in MaterialX.",
             materials=special)


def check_control(report, usd):
    job = report["input"]
    objects = report["subjects"]
    meshes = [p for o in objects.values() for p in o["paths"].values()]
    checks = {
        "three_pictures": bool(report["measurements"] and len(report["measurements"][0]["cells"]) == 3),
        "all_six_meshes": (report["source"]["render_evaluation"].get("MESH") == usd["types"].get("Mesh")
                           == report["n3"]["objects"] == len(meshes) == 6
                           and all(len(o["paths"]) == 1 for o in objects.values())),
        "local_points": all(p["n3"].get("same_local_points_at_export") for p in meshes),
        "camera": bool(usd["camera"]) and report["framing"]["drawn_camera"] == usd["camera"],
        "all_visible": all(p["n3"].get("center_hits", 0) > 0 for p in meshes),
        "assets": not (usd["unresolved_assets"] or usd["outside_export"]),
        "area_and_sky": (usd["types"].get("RectLight") == usd["types"].get("DomeLight") == 1
                         and report.get("lights", {}).get("n3_lights") == report.get("lights", {}).get("n3_domes") == 1),
        "openpbr": all(p["n3"]["shader"] == "ND_open_pbr_surface_surfaceshader" for p in meshes),
        "no_n3_diagnostics": not report["n3"]["diagnostic_paths"],
    }
    if job["id"] != "control-materials":
        checks["bindings"] = all(p["binding"].get("blender_name") == name + "Paint" and
                                  (p["n3"]["surface"] or {}).get("materials") == [p["usd"]["material"]]
                                  for name, obj in objects.items() for p in obj["paths"].values())
    if job["id"] == "control-tiles":
        checks["block_texture"] = any(t["asset"] == "./textures/Tiles.png" and t["resolved"]
                                      for p in objects["Block"]["paths"].values() for t in p["binding"]["textures"])
    report["control_checks"] = checks
    report["errors"].extend(f"control check failed: {key}" for key, ok in checks.items() if not ok)
