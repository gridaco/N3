"""Build OpenUSD, which reads USD files and speaks Hydra, into .cache/engine/.

    python3 engine/hydra/openusd.py [--jobs 3]

Everything is pinned: archives and tools are checked against a SHA-256. It takes 19
minutes with three jobs on an M4 Pro, and 1.4 GB. After an interruption, start it
again: it keeps what is finished. Does nothing when the pinned version is already here.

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


VERSION = "26.11.1"
CACHE = Path(__file__).resolve().parents[2] / ".cache/engine"
SOURCE = CACHE / f"src/OpenUSD-{VERSION}"
DEPENDENCIES = CACHE / "src/deps"
TOOLS = CACHE / "tools"
DESTINATION = CACHE / f"openusd/{VERSION}"
LIBRARY = DESTINATION / "lib/libusd_ms.dylib"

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

# One library with the scene side of Hydra. No drawing, no Python, no other file formats.
OPTIONS = (
    "--build-monolithic",
    "--usd-imaging",
    "--materialx",
    "--onetbb",
    "--no-python",
    "--no-tests",
    "--no-examples",
    "--no-tutorials",
    "--no-tools",
    "--no-docs",
    "--no-usdValidation",
    "--no-usdview",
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
)
CMAKE_OPTIONS = (
    "-DPXR_ENABLE_GL_SUPPORT=OFF",
    "-DPXR_ENABLE_METAL_SUPPORT=OFF",
    "-DPXR_BUILD_EXEC=OFF",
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


def install_tools():
    if (TOOLS / "bin/cmake").exists() and (TOOLS / "bin/ninja").exists():
        return
    run(sys.executable, "-m", "venv", TOOLS)
    with tempfile.NamedTemporaryFile("w", suffix=".txt") as requirements:
        requirements.write(REQUIREMENTS)
        requirements.flush()
        run(TOOLS / "bin/pip", "install", "--require-hashes", "--no-deps", "--requirement", requirements.name)


def build_command(jobs):
    return [
        sys.executable,
        SOURCE / "build_scripts/build_usd.py",
        DESTINATION,
        *OPTIONS,
        "--generator",
        "Ninja",
        "-j",
        jobs,
        "--src",
        DEPENDENCIES,
        "--build",
        CACHE / "build/openusd",
        "--build-args",
        "USD," + " ".join(CMAKE_OPTIONS),
    ]


def recorded_name(library):
    """The name that programs linked with this library look for when they start."""
    lines = subprocess.run(["otool", "-D", library], check=True, capture_output=True, text=True).stdout.splitlines()
    return lines[-1]


def is_finished():
    return LIBRARY.exists() and recorded_name(LIBRARY) == str(LIBRARY)


def finish():
    """Make the library known by its full path, so that programs find it without any settings.

    This comes last, so it also marks a build that ran to its end.
    """
    changed = LIBRARY.with_name("unfinished.dylib")
    shutil.copy2(LIBRARY, changed)
    run("install_name_tool", "-id", LIBRARY, changed)
    # The change breaks the signature, and macOS does not load a library without one.
    run("codesign", "--force", "--sign", "-", "--identifier", "libusd_ms", changed)
    changed.rename(LIBRARY)


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--jobs", type=int, default=max(1, os.cpu_count() // 2), help="how many to compile at once")
    jobs = parser.parse_args().jobs
    if not is_finished():
        for archive in ARCHIVES:
            download(*archive)
        unpack(ARCHIVES[0][2], SOURCE)
        install_tools()
        run(*build_command(jobs), env={**os.environ, "PATH": f"{TOOLS / 'bin'}:{os.environ['PATH']}"})
        finish()
    print(DESTINATION)
    return 0


if __name__ == "__main__":
    sys.exit(main())
