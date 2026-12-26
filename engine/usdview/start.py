"""Start one of OpenUSD's own programs with our renderer in it.

    python3 usdview/start.py usdview --renderer N3 SCENE
    python3 usdview/start.py usdrecord --renderer N3 --disableGpu SCENE PICTURE

Needs `python3 hydra/openusd.py --usdview` once.
"""

import os
from pathlib import Path
import shutil
import subprocess
import sys

ENGINE = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ENGINE / "hydra"))

import openusd  # noqa: E402

PYTHON = openusd.USDVIEW_PYTHON / "bin/python3"
PROGRAMS = openusd.USDVIEW.destination / "bin"


def build():
    """Compile the plug-in, and put next to it what OpenUSD wants to know about it. Returns that folder."""
    if not openusd.is_finished(openusd.USDVIEW.library):
        raise SystemExit("usdview is not here yet. Run `python3 engine/hydra/openusd.py --usdview`, which builds it.")
    # Not among the others, because it is made for another OpenUSD.
    target = Path(os.environ.get("CARGO_TARGET_DIR", ENGINE / "target")) / "usdview"
    say_where = "import sysconfig; print(sysconfig.get_path('include'))"
    headers = subprocess.run([PYTHON, "-c", say_where], check=True, capture_output=True, text=True).stdout.strip()
    environment = {
        **os.environ,
        "CARGO_TARGET_DIR": str(target),
        "CXXFLAGS": f"-isystem {headers}",
        "N3_OPENUSD": str(openusd.USDVIEW.destination),
    }
    openusd.run("cargo", "build", "--locked", "--release", "-p", "n3-usdview", cwd=ENGINE, env=environment)
    folder = target / "release/n3_usdview"
    folder.mkdir(exist_ok=True)
    shutil.copy2(ENGINE / "usdview/resources/plugInfo.json", folder)
    return folder


def environment(plugin):
    """What OpenUSD's programs need to know to find each other, and us."""
    (packages,) = openusd.USDVIEW.destination.glob("lib/python*/site-packages")
    return {
        **os.environ,
        "PATH": f"{PROGRAMS}:{PYTHON.parent}:{os.environ['PATH']}",
        "PXR_PLUGINPATH_NAME": str(plugin),
        "PYTHONPATH": str(packages),
        # Otherwise the normals of a mesh are gone as soon as bones move it.
        "USDSKELIMAGING_ENABLE_NORMAL_COMPUTATIONS": "1",
    }


if __name__ == "__main__":
    if len(sys.argv) < 2:
        raise SystemExit(__doc__.strip())
    program = PROGRAMS / sys.argv[1]
    os.execve(PYTHON, [str(PYTHON), str(program), *sys.argv[2:]], environment(build()))
