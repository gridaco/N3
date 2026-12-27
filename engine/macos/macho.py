"""Keep only system links and relative paths inside the app. Never edit a cached library."""

import os
from pathlib import Path
import re
import shutil
import subprocess


def output(*command):
    return subprocess.check_output(command, text=True).strip()


def links(binary):
    """Read load commands separately. A library's own name is not a dependency."""
    dependencies, paths = [], []
    minimum = None
    for block in output("otool", "-l", binary).split("Load command ")[1:]:
        kind = block.split()[2]
        if kind == "LC_RPATH":
            paths.append(re.search(r"path (.+) \(offset", block)[1])
        elif kind in ("LC_LOAD_DYLIB", "LC_LOAD_WEAK_DYLIB", "LC_REEXPORT_DYLIB", "LC_LOAD_UPWARD_DYLIB"):
            name = re.search(r"name (.+) \(offset", block)[1]
            if not name.startswith(("/usr/lib/", "/System/Library/")):
                dependencies.append(name)
        elif kind in ("LC_BUILD_VERSION", "LC_VERSION_MIN_MACOSX"):
            minimum = re.search(r"(?:minos|version) ([\d.]+)", block)[1]
    if not minimum:
        raise ValueError(f"{binary} has no macOS deployment target")
    return dependencies, paths, tuple(map(int, minimum.split(".")))


def copy_libraries(source, destination, patterns):
    """Include version aliases. Intel finds its device modules by name at run time."""
    destination.mkdir(parents=True)
    for pattern in patterns:
        files = list(source.glob(pattern))
        if not files:
            raise FileNotFoundError(source / pattern)
        for file in files:
            if file.is_symlink():
                target = os.readlink(file)
                if Path(target).name != target:
                    raise ValueError(f"expected a local alias: {file} -> {target}")
                (destination / file.name).symlink_to(target)
            else:
                shutil.copyfile(file, destination / file.name)


def binaries(contents):
    yield contents / "MacOS/n3-viewer"
    for library in sorted((contents / "Frameworks").rglob("*.dylib")):
        if not library.is_symlink():
            yield library


def relocate(contents, sdk):
    for file in binaries(contents):
        dependencies, paths, _ = links(file)
        changes = []
        viewer = file.parent == contents / "MacOS"
        if not viewer:
            changes.extend(["-id", f"@loader_path/{file.name}"])
        for path in paths:
            changes.extend(["-delete_rpath", path])
        for name in dependencies:
            if viewer:
                if name != str(sdk / "lib/libusd_ms.dylib"):
                    raise ValueError(f"viewer linked against an unexpected library: {name}")
                target = "@executable_path/../Frameworks/lib/libusd_ms.dylib"
            elif name.startswith("@rpath/") and Path(name).parent == Path("@rpath"):
                target = f"@loader_path/{Path(name).name}"
            else:
                raise ValueError(f"unexpected link from {file} to {name}")
            changes.extend(["-change", name, target])
        if changes:
            subprocess.run(["install_name_tool", *changes, file], check=True)


def inspect(contents):
    """Check again after rewriting and after unzipping. Return the newest minimum OS."""
    for alias in contents.rglob("*"):
        if alias.is_symlink():
            if Path(os.readlink(alias)).is_absolute() or contents not in alias.resolve(strict=True).parents:
                raise ValueError(f"link leaves the app: {alias}")
    versions = []
    for file in binaries(contents):
        if output("lipo", "-archs", file) != "arm64":
            raise ValueError(f"expected arm64: {file}")
        dependencies, paths, minimum = links(file)
        versions.append(minimum)
        if paths:
            raise ValueError(f"unexpected search paths on {file}: {paths}")
        if file.suffix == ".dylib" and output("otool", "-D", file).splitlines()[-1] != f"@loader_path/{file.name}":
            raise ValueError(f"unexpected install name: {file}")
        for name in dependencies:
            prefix, _, relative = name.partition("/")
            folder = {"@executable_path": contents / "MacOS", "@loader_path": file.parent}.get(prefix)
            if not folder or not relative:
                raise ValueError(f"external link from {file} to {name}")
            resolved = (folder / relative).resolve(strict=True)
            if contents / "Frameworks" not in resolved.parents or not resolved.is_file():
                raise ValueError(f"link leaves Frameworks: {name}")
    return ".".join(map(str, max(versions)))
