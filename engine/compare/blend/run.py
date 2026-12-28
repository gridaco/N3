"""Offline orchestration. Preserve evidence independently of subprocess success."""

from contextlib import contextmanager
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tempfile
import time
import zipfile

from compare import get_blender
from .jobs import ENGINE, ROOT, SCRIPTS
from .sheets import layout

sys.path.insert(0, str(ROOT))
from tools import fixtures  # noqa: E402


def prepare():
    app = get_blender.CACHE / f"blender-{get_blender.VERSION}/Blender.app/Contents/MacOS/Blender"
    if not app.is_file():
        raise FileNotFoundError(f"missing {app}")
    subprocess.run(["cargo", "build", "--locked", "--offline", "--release", "-p", "n3-compare"],
                   check=True, cwd=ENGINE)
    target = Path(os.environ.get("CARGO_TARGET_DIR", ENGINE / "target"))
    return app, (ENGINE / target / "release/n3-compare").resolve()


def save(path, value):
    with tempfile.NamedTemporaryFile(mode="w", encoding="utf-8", dir=path.parent, delete=False) as file:
        json.dump(value, file, indent=2, allow_nan=False)
        file.write("\n")
        part = Path(file.name)
    part.replace(path)


@contextmanager
def source_file(path, member):
    """Expand the verified ZIP as a unit. Both shots use relative library paths."""
    if not member:
        yield path
        return
    with tempfile.TemporaryDirectory(dir=path.parent, prefix=".shot-") as temp:
        with zipfile.ZipFile(path) as archive:
            if member not in archive.namelist():
                raise ValueError(f"archive has no {member}")
            for item in [*archive.namelist(), member]:
                if Path(item).is_absolute() or ".." in Path(item).parts:
                    raise ValueError(f"unexpected archive path {item!r}")
            archive.extractall(temp)
        yield Path(temp) / member


def step(folder, report, label, args):
    print(f"  {label}", flush=True)
    log = folder / f"{label}.log"
    start = time.monotonic()
    measurement = report["steps"][label] = {"log": log.name}
    # time(1) reports the child process, including native allocations that
    # Python tracemalloc misses. The two macOS memory figures are distinct.
    env = {k: os.environ[k] for k in ("HOME", "TMPDIR", "PATH") if k in os.environ}
    with log.open("wb") as output:
        result = subprocess.run(["/usr/bin/time", "-l", *args], cwd=folder, env=env,
                                stdout=output, stderr=subprocess.STDOUT)
    measurement.update(seconds=round(time.monotonic() - start, 3), exit=result.returncode)
    text = log.read_text(errors="replace")
    for key, suffix in (("max_rss_bytes", "maximum resident set size"), ("peak_footprint_bytes", "peak memory footprint")):
        match = re.search(r"(\d+)\s+" + suffix, text)
        if match:
            measurement[key] = int(match[1])
    if result.returncode:
        report["errors"].append(f"{label} exited {result.returncode}, see {log.name}")
    save(folder / "steps.json", report["steps"])
    return result.returncode == 0


def blender(app, file, script, folder):
    args = [app, "-b", "--factory-startup", "--disable-autoexec", "--offline-mode", "-t", "16"]
    if file:
        args.append(file)
    return [*args, "--python-exit-code", "1", "-P", SCRIPTS / script, "--", folder]


def reference(folder, report, binary, job):
    """B uses the regular translator, with the same fair settings as A."""
    width, height = job["size"]
    args = [binary, "draw", folder / "scene.usdc", "--size", f"{width}x{height}",
            "--frame", str(job["frames"][0]), "--samples", str(job["samples"]),
            "--bounces", str(job["bounces"]), "--threads", "16"]
    if job.get("usd_camera"):
        args += ["--camera", job["usd_camera"]]
    if step(folder, report, "reference", args):
        # n3-compare draw prints its verified cache entry on stdout.
        lines = (folder / "reference.log").read_text(errors="replace").splitlines()
        cache = next((Path(line) for line in lines if line.startswith("/")
                      and (Path(line) / "picture.exr").is_file()), None)
        if not cache:
            report["errors"].append("missing reference result, see reference.log")
            return
        for ext in ("exr", "json"):
            shutil.copyfile(cache / f"picture.{ext}", folder / f"reference.{ext}")


def qualify(folder, report, path, app, binary):
    job = report["input"]
    save(folder / "job.json", job)
    if path is None:
        if not step(folder, report, "create", blender(app, None, "control.py", folder)):
            return
        path = folder / "control.blend"
        job.update(bytes=path.stat().st_size, sha256=hashlib.sha256(path.read_bytes()).hexdigest())
        save(folder / "job.json", job)
    with source_file(path, job["member"]) as file:
        step(folder, report, "export", blender(app, file, "export.py", folder))
        if job["id"] != "blend-pudding":
            if step(folder, report, "original", blender(app, file, "original.py", folder)):
                original = json.loads((folder / "original.json").read_text())
                if original.get("masks"):
                    job["masks"] = original["masks"]
                    save(folder / "job.json", job)
        if job["id"] == "blend-overgrown":
            step(folder, report, "shadow", blender(app, file, "shadow.py", folder))
    if (folder / "scene.usdc").is_file():
        python = app.parents[1] / "Resources/5.3/python/bin/python3.13"
        if step(folder, report, "usd", [python, "-I", "-B", SCRIPTS / "usd.py", folder]):
            usd = json.loads((folder / "usd.json").read_text())
            job.update(usd_camera=usd["camera"], mask_paths=usd["masks"])
            if job["id"] == "blend-overgrown":
                source = json.loads((folder / "blender.json").read_text())
                lights = source.get("evaluation", {}).get(str(job["frames"][0]), {}).get("lights", {})
                job["camera_hidden_lights"] = [
                    path for path, light in usd["lights"].items()
                    if lights.get(light["name"], {}).get("camera_visible") is False
                ]
            save(folder / "job.json", job)
        step(folder, report, "inventory", [binary, "blend", folder / "inventory"])
        if job["camera"] and not job.get("usd_camera"):
            report["errors"].append("cannot verify the active camera, skipped rendering the USD")
        else:
            step(folder, report, "picture", [binary, "blend", folder / "picture"])
            if job["three_way"]:
                reference(folder, report, binary, job)
    else:
        report["errors"].append("no USD file to inspect")
    save(folder / "layout.json", layout(job))
    step(folder, report, "sheet", [binary, "blend", folder / "sheet"])
