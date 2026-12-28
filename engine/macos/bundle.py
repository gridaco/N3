"""Stage and sign a self-contained Apple silicon viewer, then archive it with its aliases."""

import json
import os
from pathlib import Path
import plistlib
import re
import shutil
import subprocess
import tempfile

from denoise import get_intel
from hydra import openusd
from . import macho, notices

ROOT = Path(__file__).resolve().parents[2]
# The editor builds its own N3.app directly in build/.
BUILD = ROOT / "build/viewer"
APP = "N3.app"
USD = openusd.PLAIN.destination
OIDN = get_intel.CACHE / "oidn" / get_intel.VERSION
SCENES = ROOT / "fixtures/usd/n3"
SAMPLES = ("artwork.usda", "room-moves.usda")
FILES = {
    *SAMPLES, "shapes.usda", "room.usda",
    "textures/poster.png", "textures/screen.png", "textures/soft-disc.png", "textures/sticker.png",
}


def metadata():
    return json.loads(macho.output(
        "cargo", "metadata", "--locked", "--format-version=1", "--filter-platform=aarch64-apple-darwin"
    ))


def version(cargo):
    return next(pkg["version"] for pkg in cargo["packages"] if pkg["name"] == "n3-viewer")


def archive(number):
    return BUILD / f"N3-{number}-macOS-arm64.zip"


def copy_scenes(destination):
    # Only our two hand-written ASCII scenes. Any change of dependencies needs review.
    todo, seen = list(SAMPLES), set()
    while todo:
        name = todo.pop()
        if name in seen:
            continue
        if name not in FILES:
            raise ValueError(f"unexpected scene dependency: {name}")
        seen.add(name)
        source = SCENES / name
        if source.is_symlink() or source.resolve() != source:
            raise ValueError(f"expected an original scene or texture: {source}")
        if source.suffix == ".usda":
            for path in re.findall(r"@([^@\n]+)@", source.read_text()):
                todo.append(str(Path(name).parent / path))
        target = destination / name
        target.parent.mkdir(exist_ok=True, parents=True)
        shutil.copyfile(source, target)
    if seen != FILES:
        raise ValueError(f"unused scene files: {FILES - seen}")


def check_intel(contents):
    # The device libraries are opened by name. Neither otool nor a launch that
    # stops at --help can tell whether they made it into the archive.
    folder = contents / "Frameworks/oidn/lib"
    for part in ("", "_core", "_device_cpu", "_device_metal"):
        library = folder / f"libOpenImageDenoise{part}.{get_intel.VERSION}.dylib"
        if library.is_symlink() or not library.is_file():
            raise FileNotFoundError(library)
    entry = folder / "libOpenImageDenoise.dylib"
    if entry.resolve(strict=True) != folder / f"libOpenImageDenoise.{get_intel.VERSION}.dylib":
        raise ValueError(f"unexpected Open Image Denoise alias: {entry}")


def stage(app, cargo):
    contents = app / "Contents"
    programs = contents / "MacOS"
    libraries = contents / "Frameworks"
    resources = contents / "Resources"
    programs.mkdir(parents=True)
    resources.mkdir()
    shutil.copy(Path(cargo["target_directory"]) / "release/n3-viewer", programs)
    shutil.copyfile(ROOT / "assets/logo/N3.icns", resources / "N3.icns")
    copy_scenes(resources / "Scenes")
    notices.collect(cargo, ROOT, OIDN, resources / "Licenses")

    # Keep the layout relative to libusd_ms. UsdMtlx looks in its own resources for
    # the standard library even on machines where the compiled-in path never existed.
    macho.copy_libraries(USD / "lib", libraries / "lib", (
        "libusd_ms.dylib", "libMaterialXCore*.dylib", "libMaterialXFormat*.dylib",
        "libosdCPU*.dylib", "libtbb.*dylib",
    ))
    # codesign treats everything in Frameworks as code. Leave resource files in
    # Resources and link them from the two places OpenUSD searches.
    for folder in ("lib/usd", "plugin/usd"):
        target = resources / "OpenUSD" / folder
        shutil.copytree(USD / folder, target)
        link = libraries / folder
        link.parent.mkdir(exist_ok=True)
        link.symlink_to(os.path.relpath(target, link.parent), target_is_directory=True)
    definitions = libraries / "lib/usd/usdMtlx/resources/libraries/stdlib/stdlib_defs.mtlx"
    if not definitions.is_file():
        raise FileNotFoundError(definitions)
    # OIDN and USD ship different versions of TBB. Each loads its own.
    macho.copy_libraries(OIDN / "lib", libraries / "oidn/lib", (
        "libOpenImageDenoise*.dylib", "libtbb.*dylib",
    ))
    check_intel(contents)
    macho.relocate(contents, USD)
    minimum = macho.inspect(contents)
    print(f"Requires macOS {minimum} or later on Apple silicon.")
    info = {
        "CFBundleDevelopmentRegion": "en",
        "CFBundleExecutable": "n3-viewer",
        "CFBundleIconFile": "N3.icns",
        "CFBundleIdentifier": "dev.n3.viewer",
        "CFBundleName": "N3",
        "CFBundleDisplayName": "N3",
        "CFBundlePackageType": "APPL",
        "CFBundleShortVersionString": version(cargo),
        "CFBundleVersion": version(cargo),
        "LSMinimumSystemVersion": minimum,
        "NSHighResolutionCapable": True,
    }
    (contents / "Info.plist").write_bytes(plistlib.dumps(info))


def sign(app):
    identity = os.environ.get("N3_SIGN_IDENTITY", "-")
    flags = ["--options", "runtime", "--timestamp"] if identity != "-" else []
    for library in macho.binaries(app / "Contents"):
        if library.suffix == ".dylib":
            subprocess.run(["codesign", "--force", "--sign", identity, *flags, library], check=True)
    subprocess.run(["codesign", "--force", "--sign", identity, *flags, app], check=True)
    subprocess.run(["codesign", "--verify", "--deep", "--strict", app], check=True)


def pack(app, zip_file):
    # With metadata beside its file, unzip adds ._ files inside the signed app.
    # Keep those records in __MACOSX where Finder can still restore them.
    subprocess.run(["ditto", "-c", "-k", "--sequesterRsrc", "--keepParent", app, zip_file], check=True)


def main():
    cargo = metadata()
    destination = archive(version(cargo))
    BUILD.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=BUILD) as scratch:
        app = Path(scratch) / APP
        stage(app, cargo)
        sign(app)
        packed = Path(scratch) / destination.name
        pack(app, packed)
        if (BUILD / APP).exists():
            (BUILD / APP).rename(Path(scratch) / "previous.app")
        app.rename(BUILD / APP)
        packed.replace(destination)
    print(destination)


if __name__ == "__main__":
    main()
