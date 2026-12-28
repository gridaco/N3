"""Offline studies of thin surfaces. Use the same USD, camera and settings in both readers."""

import argparse
import json
import os
from pathlib import Path
import statistics
import sys
import tempfile
import traceback

from .jobs import OUTPUT, SCRIPTS
from .run import fixtures, prepare, reference, save, step
from .sheets import row


# (x, y, side) in the 512 px still. Pick leaves rather than the pot or petals.
LEAVES = {"fern_02": (38, 172, 182), "potted_plant_02": (186, 40, 164), "dandelion_01": (64, 289, 155)}
FUR = "blend-fur"
SHIP = "ship_pinnace"
CATTLE = "/root/highland_cattle_surface/Fur___Highland_Cattle/Curves"
ROPES = ("/ship_pinnace/rig_ship_pinnace/cur_anchor_rope_L/BezierCurve",
         "/ship_pinnace/rig_ship_pinnace/cur_anchor_rope_R/BezierCurve_001")


def read(path):
    return json.loads(path.read_text())


def source(name):
    if name == FUR:
        fixtures.verified_blend(name)
        folder = OUTPUT / name
        report = read(folder / "report.json")
        job = report["input"]
        if report["status"] != "measured" or job["sha256"] != fixtures.BLEND[name]["sha256"] or not job["usd_camera"]:
            raise ValueError("run just engine blend blend-fur first")
        return folder / report["evidence"] / "scene.usdc", job["usd_camera"]
    return fixtures.verified_usd(name), "/Camera"


def layout(name, before):
    present = ("n3-1.exr", "N3   /   USD")
    comparison = ("reference.exr", "Cycles   /   USD")
    start = [("before.exr", "N3   /   Before")] if before else []
    label = {FUR: "Exported material", SHIP: "Authored rope diameters"}.get(name, "Authored materials")
    rows = [row(f"{label}    /    64 samples per pixel", *start, present, comparison)]
    if name in LEAVES:
        region = LEAVES[name]
        rows.append(row(f"Leaf at ({region[0]}, {region[1]})    /    Only the translucent weight changes. Same opacity.",
                        ("no-through/n3-1.exr", "N3   /   Weight zero"), present,
                        ("no-through/reference.exr", "Cycles   /   Weight zero"), comparison, crop=region))
    if name == "dandelion_01":
        crop = (208, 74, 112)
        for case, title in (("", "Original surface"), ("diffuse/", "Diffuse instead of subsurface"),
                            ("through-only/", "Translucent only")):
            rows.append(row(f"Flower at (208, 74)    /    {title}",
                            (case + "n3-1.exr", "N3"), (case + "reference.exr", "Cycles"), crop=crop))
    if name == SHIP:
        for side, x in (("Left of picture", 42), ("Right of picture", 330)):
            rows.append(row(f"{side}    /    Anchor rope    /    Meshes hidden in all four crops",
                            ("isolated/n3-1.exr", "N3   /   Authored 2 m"),
                            ("isolated/reference.exr", "Cycles   /   Authored 2 m"),
                            ("thin/n3-1.exr", "N3   /   Control 6 cm"), ("thin/reference.exr", "Cycles   /   Control 6 cm"),
                            crop=[x, 171, 140]))
    if name == FUR:
        rows.append(row("Control only    /    Same strands, replacement MaterialX hair    /    256 samples per pixel",
                        ("fiber/n3-1.exr", "N3   /   Chiang"), ("fiber/reference.exr", "Cycles   /   Chiang")))
        asset = fixtures.BLEND[name]
        credit = f'{asset["credit"]}    ·    {asset["license"]}    ·    blender.org/download/demo-files'
    else:
        asset = fixtures.POLY_HAVEN[name]
        credit = f'{", ".join(asset["credit"])}    ·    {asset["license"]}    ·    polyhaven.com/a/{name}'
    return dict(title=asset["title"], rows=rows, credit=credit,
                subtitle="512 × 512    /    16 bounces    /    Linear Rec. 709 to sRGB    /    0 EV    /    No denoising")


def check_draw(name, control, inventory, still, preview):
    """An image is insufficient. Check what the stage bound and what each camera actually saw."""
    surfaces = inventory["surfaces"]
    shaders = inventory["material_shaders"]
    if name in LEAVES:
        material = f"/{name}/_materials/{name}" + ("_leaves" if name == "potted_plant_02" else "")
        if shaders.get(material) != "ND_surface":
            raise ValueError(f"{material} lost its MaterialX surface")
        subjects = [path for path, part in surfaces.items() if material in part["materials"]]
        if not subjects:
            raise ValueError(f"nothing uses {material}")
    else:
        subjects = ROPES if name == SHIP else [CATTLE]
        count = 1 if name == SHIP else 312215
        for path in subjects:
            if surfaces.get(path, {}).get("curves") != count:
                raise ValueError(f"expected {count} curves on {path}")
        if control == "fiber" and (shaders.get("/Fiber") != "ND_surface" or "/Fiber" not in surfaces[CATTLE]["materials"]):
            raise ValueError("the replacement hair was not used")
    for frame in [still, *preview]:
        visible = frame["visible_pixels"]
        if name in LEAVES:
            if not any(visible.get(path) for path in subjects):
                raise ValueError("no visible leaf using the requested material")
        elif missing := [path for path in subjects if not visible.get(path)]:
            raise ValueError(f"no visible pixels for {missing}")
    return {path: still["visible_pixels"].get(path, 0) for path in subjects}


def check_reference(cycles, subjects):
    drawn = {item["path"] for item in cycles["objects"]}
    for path, pixels in subjects.items():
        if pixels and path not in drawn:
            raise ValueError(f"Cycles missed {path}")
    for note in cycles["notes"]:
        if "USD preview" in note["text"] or "plain display color" in note["text"]:
            raise ValueError(f"Cycles used a fallback: {note}")


def check_widths(cases):
    for path in ROPES:
        thin = cases["thin"]["visible"][path]
        wide = cases["isolated"]["visible"][path]
        if not 0 < thin < wide:
            raise ValueError(f"expected the narrower rope to cover fewer pixels on {path}, got {thin} and {wide}")


def measure_light(cells):
    # The four columns differ only in the weight of the back lobe within each pair.
    if len(cells) != 4:
        raise ValueError("missing leaf comparison")
    gains = {}
    for key, i in (("n3", 0), ("cycles", 2)):
        gain = cells[i+1]["mean_luminance"] - cells[i]["mean_luminance"]
        if not gain > 0:
            raise ValueError(f"{key} showed no transmitted light in the chosen leaf crop")
        gains[key] = gain
    return gains


def render(folder, name, source, camera, app, binary, before, control=""):
    folder.mkdir(exist_ok=True)
    job = dict(id=name, frames=[1], usd_camera=camera, size=[512, 512], bounces=16,
               samples=256 if control == "fiber" else 64, source=str(source), control=control)
    save(folder / "job.json", job)
    report = dict(steps={}, errors=[])
    python = app.parents[1] / "Resources/5.3/python/bin/python3.13"
    if not step(folder, report, "stage", [python, "-I", "-B", SCRIPTS / "stage.py", folder]):
        return report
    if before and not control:
        # Finish both reads before replacing the old binary's outputs.
        for task in ("inventory", "picture"):
            step(folder, report, "before-" + task, [before, "blend", folder / task])
        for old, new in (("read-1.json", "before-read.json"), ("picture-1.json", "before.json"), ("n3-1.exr", "before.exr")):
            if (folder / old).is_file():
                (folder / old).rename(folder / new)
    live = control in ("", "fiber")
    for task in ("inventory", "picture", "preview"):
        if task != "preview" or live:
            step(folder, report, task, [binary, "blend", folder / task])
    reference(folder, report, binary, job)
    if report["errors"]:
        return report
    inventory = read(folder / "read-1.json")
    if not control:
        report["observed"] = read(folder / "observed.json")
    report["diagnostics"] = inventory["diagnostics"]
    cycles = read(folder / "reference.json")
    report["cycles_notes"] = cycles["notes"]
    report["picture"] = read(folder / "picture-1.json")
    moves = []
    if live:
        preview = read(folder / "preview.json")
        moves = preview["moves"]
        if [move["shift_percent"] for move in moves] != [0, 1, 2, 3, 2, 1, 0]:
            raise ValueError("incomplete camera movement")
        report["preview_seconds"] = statistics.median(m["seconds"] for m in moves[1:])
        report["preview_size"] = preview["quick_size"]
    try:
        report["visible"] = check_draw(name, control, inventory, report["picture"], moves)
        check_reference(cycles, report["visible"])
    except ValueError as error:
        report["errors"].append(str(error))
    return report


def measure(root, name, app, binary, before):
    folder = root / name
    folder.mkdir()
    report = dict(steps={}, errors=[], cases={})
    try:
        path, camera = source(name)
        controls = {SHIP: ["isolated", "thin"], FUR: ["fiber"]}.get(name, ["no-through"])
        if name == "dandelion_01":
            controls.extend(["diffuse", "through-only"])
        for control in ["", *controls]:
            case = render(folder / control, name, path, camera, app, binary, before, control)
            report["cases"][control or "authored"] = case
            report["errors"].extend(f"{control or 'authored'}: {message}" for message in case["errors"])
        save(folder / "layout.json", layout(name, before))
        if step(folder, report, "sheet", [binary, "blend", folder / "sheet"]):
            report["measurements"] = read(folder / "measurements.json")
            if name in LEAVES and not report["errors"]:
                report["transmitted_light"] = measure_light(report["measurements"][1]["cells"])
            if name == SHIP and not report["errors"]:
                check_widths(report["cases"])
    except Exception as error:
        (folder / "failure.log").write_text(traceback.format_exc())
        report["errors"].append(str(error))
    report["status"] = "incomplete" if report["errors"] else "measured"
    save(folder / "report.json", report)
    return report


def main(arguments=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--before", type=Path, help="previous release-mode n3-compare for the same USD")
    parser.add_argument("names", metavar="ID", nargs="*", help=", ".join((*LEAVES, SHIP, FUR)))
    args = parser.parse_args(arguments)
    if bad := set(args.names).difference(LEAVES, (SHIP, FUR)):
        parser.error(f"unknown scene: {', '.join(sorted(bad))}")
    before = args.before
    if before:
        before = (Path(os.environ.get("N3_CALLER", ".")) / before).resolve(strict=True)
    app, binary = prepare()
    output = OUTPUT / "strands"
    output.mkdir(parents=True, exist_ok=True)
    root = Path(tempfile.mkdtemp(prefix="run-", dir=output))
    print(root, flush=True)
    results = {}
    for name in dict.fromkeys(args.names or [*LEAVES, SHIP]):
        print(name, flush=True)
        result = measure(root, name, app, binary, before)
        results[name] = result["status"]
        for error in result["errors"]:
            print(f"{name}: {error}", file=sys.stderr)
        save(root / "status.json", results)
    return int("incomplete" in results.values())


if __name__ == "__main__":
    sys.exit(main())
