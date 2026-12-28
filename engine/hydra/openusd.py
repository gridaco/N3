"""Build OpenUSD, which reads USD files and speaks Hydra, into .cache/engine/.

    python3 engine/hydra/openusd.py [--jobs 3] [--usdview]

Everything is pinned: archives and tools are checked against a SHA-256. It takes 19
minutes with three jobs on an M4 Pro, and 1.4 GB. After an interruption, start it
again: it keeps what is finished. Does nothing when the pinned version is already here.

With `--usdview` it makes another one, which has Python, everything that draws, and all
of OpenUSD's own programs, so that ours can draw inside Pixar's usdview. That takes 40
minutes and 1.2 GB, and `python3.13` has to be there.

Needs macOS with Xcode's command line tools. Nothing outside .cache/engine/ is
touched or used, not even an OpenUSD or a CMake that is already installed.
"""

import argparse
import hashlib
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
from typing import NamedTuple


VERSION = "26.11.1"
# Without links, because finished libraries know their own place.
CACHE = (Path(__file__).resolve().parents[2] / ".cache/engine").resolve()
SOURCE = CACHE / f"src/OpenUSD-{VERSION}"
DEPENDENCIES = CACHE / "src/deps"
TOOLS = CACHE / "tools"

# Address, SHA-256, and the name to keep it under. OpenUSD's own build script asks for
# the last three. It downloads what it does not find, but it would not check it.
ARCHIVES = (
    (
        f"https://github.com/PixarAnimationStudios/OpenUSD/archive/refs/tags/v{VERSION}.tar.gz",
        "7670896e224ba18cd3cdb7cb58c149eea71af0d83c1120bc7040c1e581c1a559",
        CACHE / f"downloads/OpenUSD-{VERSION}.tar.gz",
    ),
    (
        "https://github.com/AcademySoftwareFoundation/MaterialX/archive/v1.39.5.zip",
        "830b33e96069a69440df175d8ab0951b292893030d825235fbb3b3f846604dda",
        DEPENDENCIES / "v1.39.5.zip",
    ),
    (
        "https://github.com/oneapi-src/oneTBB/archive/refs/tags/v2021.12.0.zip",
        "fe6ca052b5bdd2c6e0616b360c9b0dcbcc46e01bbd0aa8fd0517c17fc58931db",
        DEPENDENCIES / "v2021.12.0.zip",
    ),
    (
        "https://github.com/PixarAnimationStudios/OpenSubdiv/archive/v3_6_1.zip",
        "f2a42d8af5b3e1d51b9d6b243c1c3bac9d6044e3715cd19968723b49231039cc",
        DEPENDENCIES / "v3_6_1.zip",
    ),
)

# The build tools, as pip wants them. The numbers are PyPI's, for macOS.
REQUIREMENTS = """\
cmake==4.5.1 --hash=sha256:0186dbbe478778bf84be5285ae3ed7efdf16cd7956aa10b150b52d3d3846c853
ninja==1.13.2 --hash=sha256:fd82e26c0706ad4ab88e5fdd26f3fab0a987a90f810160f6c322e752c6af298b
"""

# What usdview needs, besides OpenUSD. The numbers are PyPI's, for macOS and Python 3.13.
USDVIEW_REQUIREMENTS = """\
PySide6-Essentials==6.12.1 --hash=sha256:57145211a3d42fef0e03053e2e95558e9f46e719a7144533b04d50820666c66c
shiboken6==6.12.1 --hash=sha256:65674daaf4722d392c7d01859bf26a38e878a7a7d9d49ae2a8eba49ff70df084
PyOpenGL==4.0.0 --hash=sha256:0defe8fb3b230d6e29e19c0527825d2a49bef2837be0c5a0b41885e14b05624f
Jinja2==3.1.6 --hash=sha256:85ece4451f492d0c13c5dd7c13a64681a86afae63a5f347908daf103ce6d2f67
MarkupSafe==3.0.4 --hash=sha256:73e77980c7207854f00fc4e71fb1626868d5740ab4012623d55c7a99ad122a72
"""
USDVIEW_PYTHON = CACHE / "usdview-python"

# One library, and no other file formats.
OPTIONS = (
    "--build-monolithic",
    "--usd-imaging",
    "--materialx",
    "--onetbb",
    "--no-tests",
    "--no-examples",
    "--no-tutorials",
    "--no-docs",
    "--no-ptex",
    "--no-openvdb",
    "--no-zlib",
    "--no-embree",
    "--no-prman",
    "--no-openimageio",
    "--no-opencolorio",
    "--no-alembic",
    "--no-draco",
    "--no-compiler-cache",
    "--ignore-homebrew",
    # Sign without a certificate. Otherwise it looks for one, and needs the whole Xcode for that.
    "--codesign-id",
    "-",
)
CMAKE_OPTIONS = ("-DPXR_BUILD_EXEC=OFF",)


class Kind(NamedTuple):
    """One way to build it."""

    destination: Path
    # Where the compiler works.
    workshop: Path
    options: tuple
    cmake_options: tuple = ()

    @property
    def library(self):
        return self.destination / "lib/libusd_ms.dylib"


# Only the scene side of Hydra. No drawing, no Python.
PLAIN = Kind(
    CACHE / f"openusd/{VERSION}",
    CACHE / "build/openusd",
    ("--no-python", "--no-tools", "--no-usdValidation", "--no-usdview"),
    (
        "-DPXR_ENABLE_GL_SUPPORT=OFF", "-DPXR_ENABLE_METAL_SUPPORT=OFF",
        # CMake installs the standard library in the usdMtlx plugin. Keep that copy
        # and drop the other location. Even looking there can trigger a Documents
        # permission prompt on the Mac that built the app.
        "-DCMAKE_CXX_FLAGS=-UPXR_MATERIALX_STDLIB_DIR",
    ),
)
USDVIEW = Kind(
    CACHE / f"openusd/{VERSION}-usdview",
    CACHE / "build/openusd-usdview",
    ("--python", "--tools", "--usdValidation", "--usdview"),
)


def run(*command, **options):
    subprocess.run([str(part) for part in command], check=True, **options)


def sha256(path):
    digest = hashlib.sha256()
    with path.open("rb") as file:
        while block := file.read(1 << 20):
            digest.update(block)
    return digest.hexdigest()


def download(url, expected, path):
    """Fetch a file and check it. Always from the start, because GitHub refuses to go on in the middle."""
    if path.exists() and sha256(path) == expected:
        return
    path.parent.mkdir(parents=True, exist_ok=True)
    part = path.with_name(path.name + ".part")
    run("curl", "--fail", "--location", "--output", part, url)
    if sha256(part) != expected:
        part.unlink()
        raise ValueError(f"{url} is not the recorded file; the download was removed")
    part.rename(path)


def unpack(archive, destination):
    """Unpack an archive that holds one folder. An interrupted run leaves nothing that looks finished."""
    if destination.exists():
        return
    destination.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=destination.parent, prefix=".unfinished-") as scratch:
        run("tar", "-xzf", archive, "-C", scratch)
        (folder,) = Path(scratch).iterdir()
        folder.rename(destination)


def install(folder, python, requirements):
    """Make a Python of our own, with exactly these packages."""
    if (folder / "finished").exists():
        return
    run(python, "-m", "venv", folder)
    with tempfile.NamedTemporaryFile("w", suffix=".txt") as list_of_all:
        list_of_all.write(requirements)
        list_of_all.flush()
        run(folder / "bin/pip", "install", "--require-hashes", "--no-deps", "--requirement", list_of_all.name)
    (folder / "finished").touch()


def build_command(kind, python, jobs):
    return [
        python,
        SOURCE / "build_scripts/build_usd.py",
        kind.destination,
        *OPTIONS,
        *kind.options,
        "--generator",
        "Ninja",
        "-j",
        jobs,
        "--src",
        DEPENDENCIES,
        "--build",
        kind.workshop,
        "--build-args",
        "USD," + " ".join(CMAKE_OPTIONS + kind.cmake_options),
    ]


def recorded_name(library):
    """The name that programs linked with this library look for when they start."""
    lines = subprocess.run(["otool", "-D", library], check=True, capture_output=True, text=True).stdout.splitlines()
    return lines[-1]


def searches_build_folder(library):
    """UsdMtlx appends this path even when the caller supplies a search path.

    Look for its ending so that we also catch a ZIP built on another Mac.
    """
    return f"/openusd/{VERSION}/libraries\0".encode() in library.read_bytes()


def is_finished(library):
    if not library.exists() or recorded_name(library) != str(library):
        return False
    # Upgrade earlier plain SDKs. Pixar's separate usdview installation stays as it is.
    return library != PLAIN.library or not searches_build_folder(library)


def finish(library):
    """Make the library known by its full path, so that programs find it without any settings.

    This comes last, so it also marks a build that ran to its end.
    """
    changed = library.with_name("unfinished.dylib")
    shutil.copy2(library, changed)
    run("install_name_tool", "-id", library, changed)
    # The change breaks the signature, and macOS does not load a library without one.
    run("codesign", "--force", "--sign", "-", "--identifier", "libusd_ms", changed)
    changed.rename(library)


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--jobs", type=int, default=max(1, os.cpu_count() // 2), help="how many to compile at once")
    parser.add_argument("--usdview", action="store_true", help="the one for Pixar's usdview")
    wanted = parser.parse_args()
    kind = USDVIEW if wanted.usdview else PLAIN
    if not is_finished(kind.library):
        for archive in ARCHIVES:
            download(*archive)
        unpack(ARCHIVES[0][2], SOURCE)
        install(TOOLS, sys.executable, REQUIREMENTS)
        python = sys.executable
        if wanted.usdview:
            install(USDVIEW_PYTHON, "python3.13", USDVIEW_REQUIREMENTS)
            python = USDVIEW_PYTHON / "bin/python3"
        path = f"{TOOLS / 'bin'}:{USDVIEW_PYTHON / 'bin'}:{os.environ['PATH']}"
        run(*build_command(kind, python, wanted.jobs), env={**os.environ, "PATH": path})
        if kind == PLAIN and searches_build_folder(kind.library):
            raise ValueError("OpenUSD still searches the build folder for MaterialX")
        finish(kind.library)
    print(kind.destination)
    return 0


if __name__ == "__main__":
    sys.exit(main())
