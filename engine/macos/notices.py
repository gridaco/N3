"""Redistribution notices from the exact inputs used for this build."""

from collections import defaultdict
from pathlib import Path
import shutil

from hydra import openusd
from .macho import output


# These publish their MIT terms in the upstream repository but omit the files
# from crates.io. Keep the attributions and the revisions in MIT.txt together.
MIT = {
    "accesskit", "block2", "dispatch", "dispatch2", "ecolor", "egui", "egui-winit", "emath",
    "epaint", "objc-sys", "objc2", "objc2-app-kit", "objc2-core-data", "objc2-core-foundation",
    "objc2-core-graphics", "objc2-core-image", "objc2-encode", "objc2-foundation", "objc2-io-surface",
    "objc2-metal", "objc2-metal-fx", "objc2-quartz-core", "objc2-uniform-type-identifiers", "profiling",
}


def crates(cargo):
    # cargo metadata unifies features across *all* workspace members. Use the
    # viewer's own tree to select packages and metadata to find their sources.
    packages = {(p["name"], "v" + p["version"]): p for p in cargo["packages"]}
    tree = output("cargo", "tree", "--locked", "-p", "n3-viewer", "--edges", "normal", "--prefix", "none")
    for key in sorted({tuple(line.split()[:2]) for line in tree.splitlines()}):
        package = packages[key]
        if package["id"] not in cargo["workspace_members"]:
            yield package


def rust(cargo, destination):
    library = Path(output("rustc", "--print", "sysroot")) / "share/doc/rust/COPYRIGHT-library.html"
    shutil.copyfile(library, destination / "Rust standard library.html")
    # Many crates carry identical texts. Keep each once, with the names it applies to.
    groups = defaultdict(list)
    for package in crates(cargo):
        folder = Path(package["manifest_path"]).parent
        files = sorted(f for f in folder.iterdir() if f.is_file() and
                       f.name.upper().startswith(("LICENSE", "LICENCE", "UNLICENSE", "COPYING", "NOTICE", "COPYRIGHT")))
        if not files:
            if package["name"] not in MIT or "MIT" not in package["license"]:
                raise ValueError(f"missing license for {folder.name}")
            files = [Path(__file__).with_name("MIT.txt")]
        for file in files:
            groups[file.read_text().strip()].append(f'{folder.name} ({package["license"]})')
    with (destination / "Rust crates.txt").open("w") as notices:
        for text, names in groups.items():
            print(*names, sep="\n", file=notices)
            print(f"\n{text}\n\n", file=notices)


def collect(cargo, root, oidn, destination):
    destination.mkdir()
    rust(cargo, destination)
    dependencies = openusd.DEPENDENCIES
    shaders = root / "engine/render/src"
    files = {
        "N3 and scenes.txt": root / "LICENSE",
        "Inter.txt": root / "assets/fonts/inter/LICENSE.txt",
        "OpenUSD.txt": openusd.SOURCE / "LICENSE.txt",
        "OpenUSD NOTICE.txt": openusd.SOURCE / "NOTICE.txt",
        "OpenSubdiv.txt": dependencies / "OpenSubdiv-3_6_1/LICENSE.txt",
        "OpenSubdiv NOTICE.txt": dependencies / "OpenSubdiv-3_6_1/NOTICE.txt",
        "oneTBB.txt": dependencies / "oneTBB-2021.12.0/LICENSE.txt",
        "oneTBB third-party-programs.txt": dependencies / "oneTBB-2021.12.0/third-party-programs.txt",
        "MaterialX.txt": dependencies / "MaterialX-1.39.5/LICENSE",
        "MaterialX third-party.txt": dependencies / "MaterialX-1.39.5/THIRD-PARTY.md",
        "OpenPBR.txt": shaders / "openpbr/LICENSE",
    }
    for name, source in files.items():
        shutil.copyfile(source, destination / name)
    for name in ("LICENSE", "third-party-programs", "third-party-programs-DPCPP", "third-party-programs-oneTBB"):
        shutil.copyfile(oidn / f"doc/{name}.txt", destination / f"Open Image Denoise {name}.txt")
    with (destination / "Shaders.txt").open("w") as notices:
        for name in ("openpbr/openpbr.wgsl", "shaders/noise.wgsl"):
            header = (shaders / name).read_text().split("\n\n", 1)[0]
            if "Copyright" not in header:
                raise ValueError(f"missing notice in {name}")
            print(header.replace("// ", "").replace("\n//\n", "\n\n"), file=notices)
            print(file=notices)
        print("The OpenPBR fuzz table comes from ltc-sheen by Tizian Zeltner, Brent Burley"
              " and Matt Jen-Yuan Chiang (Apache License 2.0).", file=notices)
