"""Unpack the real ZIP outside the checkout. Compare the pixels, with and without the SDK."""

import argparse
import json
from pathlib import Path
import plistlib
import shutil
import struct
import subprocess
import tempfile

from hydra import openusd
from . import bundle, macho, notices


def isolated(root, viewer):
    """A clean environment alone would still let the dynamic loader see the checkout."""
    denied = [bundle.ROOT, viewer.parent, "/Users", "/opt", "/usr/local", "/private/tmp"]
    rules = " ".join(f"(subpath {json.dumps(str(path))})" for path in denied)
    profile = (f"(version 1) (allow default) (deny network*) (deny file-read* {rules}) "
               f"(allow file-read* (subpath {json.dumps(str(root))}))")
    sandbox = ["/usr/bin/sandbox-exec", "-p", profile]
    env = {"HOME": str(root), "TMPDIR": str(root), "PATH": "/usr/bin:/bin", "LC_ALL": "C"}
    for file in (viewer, bundle.USD / "lib/libusd_ms.dylib", bundle.OIDN / "lib/libOpenImageDenoise.dylib",
                 bundle.SCENES / "artwork.usda"):
        file.resolve(strict=True)
        probe = subprocess.run([*sandbox, "/usr/bin/head", "-c", "1", file], capture_output=True, env=env, cwd=root)
        if probe.returncode == 0 or b"Operation not permitted" not in probe.stderr:
            raise RuntimeError(f"could not prove isolation of {file}: {probe.stderr!r}")
    return sandbox, env


def pixels(png):
    # sips decodes the PNG to uncompressed BGR. At 320 pixels the rows need no padding.
    bmp = png.with_suffix(".bmp")
    subprocess.run(["sips", "-s", "format", "bmp", png, "--out", bmp], check=True, stdout=subprocess.DEVNULL)
    data = bmp.read_bytes()
    start, = struct.unpack_from("<I", data, 10)
    width, height, planes, bits, compression = struct.unpack_from("<iiHHI", data, 18)
    if (width, abs(height), planes, bits, compression) != (320, 180, 1, 24, 0):
        raise ValueError(f"unexpected picture format for {png}")
    picture = data[start:]
    if len(picture) != width * abs(height) * 3 or picture == picture[:3] * (width * abs(height)):
        raise ValueError(f"blank or truncated picture: {png}")
    return picture


def film(root, command, scene, name, frame, env):
    folder = root / name
    run = subprocess.run([*command, "film", scene, folder, "--from", str(frame), "--to", str(frame),
                          "--size", "320x180", "--samples", "16", "--shutter", "0", "--exposure", "0"],
                         cwd=root, env=env, capture_output=True, text=True)
    if run.returncode or "Not shown:" in run.stderr or "1 of 1 pictures" not in run.stderr:
        raise RuntimeError(f"failed to draw {name}: {run.stderr}")
    return folder / "0001.png"


def compare(root, viewer, contents, sandbox, env):
    evidence = bundle.BUILD / "verification"
    evidence.mkdir(exist_ok=True)
    previous = None
    for name, frame in (("artwork", 1), ("room-moves", 1), ("room-moves", 24)):
        label = f"{name}-{frame}"
        source = bundle.SCENES / f"{name}.usda"
        reference = film(root, [viewer], source, f"{label}-first", frame, env)
        again = film(root, [viewer], source, f"{label}-second", frame, env)
        if pixels(reference) != pixels(again):
            raise ValueError(f"the source viewer did not repeat its picture of {label}")
        scene = contents / "Resources/Scenes" / source.name
        moved = film(root, [*sandbox, contents / "MacOS/n3-viewer"], scene, label, frame, env)
        got = pixels(moved)
        if got != pixels(reference):
            raise ValueError(f"the moved viewer drew a different picture of {label}")
        if got == previous:
            raise ValueError(f"the picture did not change at {label}")
        previous = got
        shutil.copyfile(moved, evidence / f"{label}.png")
        print(f"{label}: all 57,600 pixels match both source renders.")


def same_files(source, moved):
    """The sample scenes only exercise a fraction of the plugins and MaterialX definitions."""
    def files(folder):
        return {file.relative_to(folder) for file in folder.rglob("*") if file.is_file()}

    expected = files(source)
    if not expected:
        raise ValueError(f"no files in {source}")
    different = expected ^ files(moved)
    if different:
        raise ValueError(f"unexpected or missing files in {moved}: {sorted(map(str, different))}")
    for name in expected:
        if (source / name).read_bytes() != (moved / name).read_bytes():
            raise ValueError(f"changed file: {moved / name}")


def materialx(root, contents, sandbox, env):
    """Ask the shipped OpenUSD itself, without needing a graphics device."""
    libraries = contents / "Frameworks/lib"
    probe = root / "materialx"
    subprocess.run([
        "xcrun", "clang++", "-std=c++17", "-isystem", bundle.USD / "include", "-L", libraries,
        "-Wl,-headerpad_max_install_names", Path(__file__).with_name("materialx.cpp"),
        "-lusd_ms", "-lMaterialXCore", "-o", probe,
    ], check=True)
    # The libraries have loader-relative names. Link this test program into the
    # app from outside, so the signed contents stay exactly as they were.
    changes = []
    for name in macho.links(probe)[0]:
        target = libraries / Path(name).name
        changes.extend(["-change", name, f"@executable_path/{target.relative_to(root)}"])
    subprocess.run(["install_name_tool", *changes, probe], check=True)
    subprocess.run(["codesign", "--force", "--sign", "-", probe], check=True)
    expected = contents / "Resources/OpenUSD/lib/usd/usdMtlx/resources/libraries"
    subprocess.run([*sandbox, probe, expected], cwd=root, env=env, check=True)


def verify(zip_file, cargo, draw):
    signature = ["codesign", "--verify", "--strict", "--deep"]
    # ditto understands Apple's metadata. A plain extractor must get a valid app too.
    with tempfile.TemporaryDirectory(dir="/private/tmp", prefix="n3 unzip ") as ordinary:
        subprocess.run(["/usr/bin/unzip", "-q", zip_file, "-d", ordinary], check=True)
        subprocess.run([*signature, Path(ordinary) / bundle.APP], check=True)
    with tempfile.TemporaryDirectory(dir="/private/tmp", prefix="n3 verify ") as temporary:
        root = Path(temporary).resolve()
        subprocess.run(["ditto", "-x", "-k", zip_file, root], check=True)
        app = (root / bundle.APP).rename(root / "Renamed Viewer.app")
        contents = app / "Contents"
        if sorted(p.name for p in root.glob("*.app")) != [app.name]:
            raise ValueError("expected one N3 app in the ZIP")
        if sorted(p.name for p in (contents / "MacOS").iterdir()) != ["n3-viewer"]:
            raise ValueError("unexpected executable in the app")
        subprocess.run([*signature, app], check=True)
        info = plistlib.loads((contents / "Info.plist").read_bytes())
        if (info["CFBundleName"], info["CFBundleDisplayName"], info["CFBundleIdentifier"]) != ("N3", "N3", "dev.n3.viewer"):
            raise ValueError("unexpected viewer name or bundle identifier")
        if info["CFBundleExecutable"] != "n3-viewer" or info["CFBundleIconFile"] != "N3.icns":
            raise ValueError("unexpected viewer executable or icon")
        version = bundle.version(cargo)
        if info["CFBundleShortVersionString"] != version or info["CFBundleVersion"] != version:
            raise ValueError("wrong viewer version")
        if info["LSMinimumSystemVersion"] != macho.inspect(contents):
            raise ValueError("wrong macOS version")
        if openusd.searches_build_folder(contents / "Frameworks/lib/libusd_ms.dylib"):
            raise ValueError("the app searches the build folder for MaterialX")
        bundle.check_intel(contents)
        for file in ("Frameworks/lib/usd/plugInfo.json", "Frameworks/plugin/usd/plugInfo.json",
                     "Frameworks/lib/usd/usdMtlx/resources/libraries/stdlib/stdlib_defs.mtlx"):
            if not (contents / file).is_file():
                raise FileNotFoundError(file)
        for folder in ("lib/usd", "plugin/usd"):
            same_files(bundle.USD / folder, contents / "Frameworks" / folder)
        resources = contents / "Resources"
        if (resources / "N3.icns").read_bytes() != (bundle.ROOT / "assets/logo/N3.icns").read_bytes():
            raise ValueError("changed viewer icon")
        bundle.copy_scenes(root / "Scenes")
        same_files(root / "Scenes", resources / "Scenes")
        notices.collect(cargo, bundle.ROOT, bundle.OIDN, root / "Licenses")
        same_files(root / "Licenses", resources / "Licenses")
        viewer = Path(cargo["target_directory"]) / "release/n3-viewer"
        sandbox, env = isolated(root, viewer)
        materialx(root, contents, sandbox, env)
        command = [*sandbox, contents / "MacOS/n3-viewer"]
        subprocess.run([*command, "--help"], env=env, cwd=root, check=True, stdout=subprocess.DEVNULL)
        reported = subprocess.check_output([*command, "--version"], env=env, cwd=root, text=True).strip()
        if reported != f"N3 {version}":
            raise ValueError(f"unexpected viewer version: {reported}")
        print(f"Verified {zip_file.name} away from the checkout, with no network.")
        if draw:
            compare(root, viewer, contents, sandbox, env)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("archive", nargs="?", type=Path, help="ZIP to check, absolute or relative to the repository root")
    parser.add_argument("--no-draw", action="store_true", help="check packaging only, on a Mac without Metal")
    args = parser.parse_args()
    data = bundle.metadata()
    archive = bundle.ROOT / args.archive if args.archive else bundle.archive(bundle.version(data))
    verify(archive, data, not args.no_draw)
