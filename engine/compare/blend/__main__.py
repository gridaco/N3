"""Run selected demos without network access or modifying a cached input."""

import argparse
from pathlib import Path
import os
import subprocess
import sys
import tempfile
import traceback

from compare import get_blender
from .jobs import CONTROLS, ENGINE, OUTPUT, ROOT, job_for
from .report import inspect
from .run import qualify, save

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


def main(arguments=None):
    parser = argparse.ArgumentParser(description="Compare cached Blender demos offline. Large files require an ID.")
    parser.add_argument("names", metavar="ID", nargs="*", help=", ".join((*CONTROLS, *fixtures.BLEND)))
    names = parser.parse_args(arguments).names
    if bad := set(names).difference(fixtures.BLEND, CONTROLS):
        parser.error(f"unknown Blender fixture: {', '.join(sorted(bad))}")
    if not names:
        names = [key for key, source in fixtures.BLEND.items() if not source["large"]]
    ready, errors = {}, {}
    for name in dict.fromkeys(names):
        try:
            ready[name] = None if name in CONTROLS else fixtures.verified_blend(name)
        except (ValueError, OSError) as error:
            errors[name] = str(error)
            print(f"{name}: {error}", file=sys.stderr)
    if errors:
        print("Check the cache and run: just fixtures " + " ".join(errors), file=sys.stderr)
    if ready:
        try:
            app, binary = prepare()
        except (OSError, subprocess.CalledProcessError) as error:
            errors.update(dict.fromkeys(ready, f"{error}. Run just engine setup first."))

    failed = False
    for name in dict.fromkeys(names):
        root = OUTPUT / name
        root.mkdir(parents=True, exist_ok=True)
        folder = Path(tempfile.mkdtemp(prefix="run-", dir=root))
        report = {"input": job_for(name, fixtures.BLEND.get(name)), "evidence": folder.name, "steps": {}, "errors": []}
        print(f"{name}  {folder}", flush=True)
        if name in errors:
            report["errors"].append(errors[name])
        else:
            for action, args in ((qualify, (ready[name], app, binary)), (inspect, ())):
                try:
                    action(folder, report, *args)
                except Exception as error:
                    # Keep a worker or a malformed intermediate from losing the other scenes.
                    log = f"{action.__name__}.log"
                    (folder / log).write_text(traceback.format_exc())
                    report["errors"].append(f"{type(error).__name__}: {error}, see {log}")
        report["status"] = "incomplete" if report["errors"] else "measured"
        for error in report["errors"]:
            print(f"  {error}", file=sys.stderr)
        failed |= bool(report["errors"])
        for directory in (folder, root):
            save(directory / "report.json", report)
        print(f'  {report["status"]}  {root / "report.json"}', flush=True)
    return int(failed)


if __name__ == "__main__":
    sys.exit(main())
