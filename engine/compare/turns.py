"""Make the nine 1080p window comparisons repeatable without editing their still scenes.

Open one of the resulting layers in the inspector or with n3-compare live or play.
At time 12 the camera has exactly its authored transform.
"""

import argparse
import json
import os
import platform
import subprocess
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
SCENES = ROOT / "fixtures" / "usd" / "n3"
TURNS = ROOT / ".cache" / "engine" / "turns"

# Camera parents and authored operations, in order. USD composes xformOpOrder
# as a whole. Overriding the array must keep every weaker operation.
CAMERAS = {
    "artwork": ("Stage", "translate rotateX"),
    "neon": ("Hall", "translate rotateY rotateX"),
    "many-lights": ("Hall", "translate rotateX"),
    "rare-looks": ("Looks", "translate"),
    "rooms": ("House", "translate rotateY rotateX"),
    "chess-set": ("Table", "translate rotateXYZ"),
    "ball-chart": ("Chart", "translate"),
}


def turn(name, parent, operations):
    scene = SCENES / f"{name}.usda"
    order = ", ".join(f'"xformOp:{op}"' for op in operations.split())
    source = scene.read_text(encoding="utf-8")
    camera = source.partition('def Camera "Camera"')[2].partition("}")[0]
    if f'def Xform "{parent}"' not in source or f"xformOpOrder = [{order}]" not in camera:
        raise ValueError(f"Check the camera and its transform in {scene}")
    path = TURNS / scene.name
    path.write_text(
        f"""#usda 1.0
(
    startTimeCode = 0
    endTimeCode = 24
    timeCodesPerSecond = 24
    metersPerUnit = 1
    upAxis = "Y"
    renderSettingsPrimPath = "/Render/Settings"
    subLayers = [@{os.path.relpath(scene, TURNS.resolve())}@]
)
over "{parent}" {{
    over "Camera" {{
        float xformOp:rotateY:orbit.timeSamples = {{ 0: -15, 24: 15 }}
        uniform token[] xformOpOrder = ["xformOp:rotateY:orbit", {order}]
    }}
}}
""",
        encoding="utf-8",
    )
    return path


def examples():
    # The two examples in the inspector guide are already animated.
    for name in ("glass", "drink"):
        yield name, SCENES / f"{name}-moves.usda"


def stages():
    yield from examples()
    TURNS.mkdir(parents=True, exist_ok=True)
    for name, (parent, ops) in CAMERAS.items():
        yield name, turn(name, parent, ops)


def timing():
    for number in range(1, 4):
        for name, path in examples():
            yield f"{name}-{number}", path


def machine():
    # Report the hardware for context. The chip never determines whether a run is valid.
    try:
        chip = subprocess.check_output(["sysctl", "-n", "machdep.cpu.brand_string"], text=True)
    except (OSError, subprocess.CalledProcessError):
        chip = ""
    return {"chip": chip.strip() or None, "macOS": platform.mac_ver()[0] or None}


def measure(program, folder, scenes, *, speed=False):
    """The window runs before the references. Leave the live workload alone in both modes."""
    folder.mkdir(parents=True)  # Never mix sheets from two runs.
    summary = {}
    status = 0
    for name, path in scenes:
        output = folder / name
        command = [
            program, "live", path, "--frame", "0", "--to", "24",
            "--size", "1920x1080", "--samples", "4" if speed else "1024", "--out", output,
        ]
        result = subprocess.run(command, check=False)
        sheet = output / "numbers.json"
        if result.returncode not in (0, 1) or not sheet.is_file():
            summary[name] = {"exit": result.returncode, "error": "no comparison"}
            status = 2
            continue
        report = json.loads(sheet.read_text(encoding="utf-8"))
        glance = report["on_the_way"]
        fps = report["pictures_a_second"]
        summary[name] = {
            "exit": result.returncode,
            "pictures_a_second": fps,
            "frame": report.get("on_the_way_frame"),
            "samples": glance["samples"],
            "problems": report["problems"],
            "leaves_out": report["leaves_out"],
        }
        if speed:
            # A noisy four-sample reference can't judge image quality. Keep its full
            # verdict in the report, but check that we timed the intended preview.
            drawn = glance["drawn"]
            summary[name]["drawn"] = drawn
            ok = glance["samples"] > 0 and drawn == [960, 540] and report["size"] == [1920, 1080]
            ok = ok and not report["problems"] and not report["leaves_out"]
            print(f"{name}  {fps:.2f} fps" + ("" if ok else "  check report"), flush=True)
            status = max(status, int(not ok))
        else:
            summary[name]["visible"] = glance["visible"]
            print(f"{name}  {fps:.2f} fps  FLIP {glance['visible']:.6f}", flush=True)
            status = max(status, result.returncode)
    if speed:
        summary = {"machine": machine(), "runs": summary}
    (folder / "summary.json").write_text(json.dumps(summary, indent=2) + "\n", encoding="utf-8")
    return status


def main(arguments=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--out", type=Path, help="run all comparisons in a new folder")
    parser.add_argument("--speed", action="store_true", help="time Glass and Drink three times each")
    args = parser.parse_args(arguments)
    if args.speed and not args.out:
        parser.error("--speed requires --out")
    if args.out:
        if not args.speed and not (ROOT / ".cache/fixtures/chess-set/chess_set.usda").is_file():
            # USD can open the stage even when it cannot load the chess pieces.
            # Find out before tracing nine sets of finished pictures.
            parser.error(
                "missing Chess Set in the checkout with turns.py. Run `just fixtures chess-set` there first."
            )
        program = Path(os.environ["CARGO_TARGET_DIR"]) / "release" / "n3-compare"
        if args.speed:
            return measure(program, args.out, timing(), speed=True)
        return measure(program, args.out, stages())
    for _, path in stages():
        print(path.relative_to(ROOT))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
