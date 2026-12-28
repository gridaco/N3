"""Download the test scenes that are too big for the repository.

    fixtures.py            list them
    fixtures.py NAME ...   download into .cache/fixtures/NAME

A scene appears under its name only when it is complete, so an interrupted run
leaves nothing that looks finished. Every source is pinned: Git checks files
against a commit, downloads are checked against their SHA-256 hashes.
"""

import argparse
import hashlib
import json
from pathlib import Path
import subprocess
import sys
import tempfile


ROOT = Path(__file__).resolve().parents[1]
CACHE = ROOT / ".cache/fixtures"
BLEND = json.loads((ROOT / "fixtures/blend/provenance.json").read_text(encoding="utf-8"))
POLY_HAVEN = json.loads((ROOT / "fixtures/usd/polyhaven.json").read_text(encoding="utf-8"))
USD_ASSETS = "https://github.com/usd-wg/assets"
USD_ASSETS_COMMIT = "091bb5c6f8eb665ad4cf9d6c10025cecc07eda88"


def run(*command):
    subprocess.run([str(part) for part in command], check=True)


def from_git(scratch, url, commit, folder):
    """Fetch one folder of one commit and return it."""
    run("git", "init", "--quiet", scratch)
    git = ("git", "-C", scratch)
    run(*git, "remote", "add", "origin", url)
    run(*git, "sparse-checkout", "set", "--no-cone", f"/{folder}/")
    run(*git, "fetch", "--quiet", "--depth", "1", "--filter", "blob:none", "origin", commit)
    run(*git, "checkout", "--quiet", "FETCH_HEAD")
    return scratch / folder


def sha256(path):
    digest = hashlib.sha256()
    with path.open("rb") as file:
        while block := file.read(1 << 20):
            digest.update(block)
    return digest.hexdigest()


def verify(path, expected, size=None):
    if not path.is_file():
        raise FileNotFoundError(f"missing {path}")
    if (size is not None and path.stat().st_size != size) or sha256(path) != expected:
        raise ValueError(f"{path} is not the recorded file (size or SHA-256 mismatch)")
    return path


def download(url, expected, suffix, size=None):
    """Keep only interrupted transfers. A complete file with the wrong digest cannot be resumed."""
    part = CACHE / f"{expected[:16]}{suffix}"
    if not part.exists() or sha256(part) != expected:
        if size is not None and part.is_file() and part.stat().st_size >= size:
            # A complete corrupt transfer would otherwise loop on HTTP 416.
            part.unlink()
        run("curl", "--fail", "--location", "--continue-at", "-", "--output", part, url)
    try:
        return verify(part, expected, size)
    except ValueError:
        part.unlink()
        raise ValueError(f"{url} is not the recorded file; the download was removed") from None


def from_zip(scratch, url, expected):
    """Download an archive, check it and return its contents.

    The archive stays beside the finished scenes until it is unpacked, so a
    broken download of several gigabytes can continue where it stopped.
    """
    archive = download(url, expected, ".zip")
    contents = scratch / "contents"
    run("unzip", "-q", archive, "-d", contents)
    archive.unlink()
    return contents


def from_files(scratch, source):
    """Keep the USD layer and textures at their authored relative paths."""
    contents = scratch / "contents"
    for name, record in source["files"].items():
        if Path(name).is_absolute() or ".." in Path(name).parts:
            raise ValueError(f"unexpected fixture path {name!r}")
        target = contents / name
        target.parent.mkdir(parents=True, exist_ok=True)
        download(record["url"], record["sha256"], ".part", record["bytes"]).rename(target)
    return contents


def verified_usd(name):
    """Verify every file before measuring. This never initiates a download."""
    source = POLY_HAVEN[name]
    for relative, record in source["files"].items():
        verify(CACHE / name / relative, record["sha256"], record["bytes"])
    return CACHE / name / source["scene"]


def from_blend(scratch, source):
    """Keep the upstream file, including the ZIP, so offline checks can verify every asset."""
    contents = scratch / "contents"
    contents.mkdir()
    url = source["url"]
    download(url, source["sha256"], ".part", source["bytes"]).rename(contents / Path(url).name)
    return contents


def verified_blend(name):
    """The offline runner uses this, never fetch()."""
    source = BLEND[name]
    path = CACHE / name / Path(source["url"]).name
    return verify(path, source["sha256"], source["bytes"])


SCENES = {
    "chess-set": (
        "a product scene, 39 MB, CC-BY-4.0",
        from_git, USD_ASSETS, USD_ASSETS_COMMIT, "full_assets/OpenChessSet",
    ),
    "shader-ball": (
        "the standard ball for judging materials, 27 MB, CC-BY-4.0",
        from_git, USD_ASSETS, USD_ASSETS_COMMIT, "full_assets/StandardShaderBall",
    ),
    "jungle-ruins": (
        "the one large scene, 4.3 GB to download and 7.4 GB on disk, CC-BY-4.0",
        from_zip, "https://cdrdv2.intel.com/v1/dl/getContent/844047",
        "f6b44e81af0515161eb9e2a5cf6f7c24bb82beda439fb8e82c4e5ad479881bee",
    ),
}


for name, source in POLY_HAVEN.items():
    size = sum(file["bytes"] for file in source["files"].values())
    summary = f'{source["title"]}, Poly Haven USD 1k, {size / 1e6:.1f} MB, {source["license"]}'
    SCENES[name] = (summary, from_files, source)


for name, source in BLEND.items():
    summary = f'{source["title"]}, {source["bytes"] / 1e6:g} MB, {source["license"]}'
    if source["large"]:
        summary += " (large, opt-in)"
    SCENES[name] = (summary, from_blend, source)


def fetch(name):
    """Download one scene unless it is already here."""
    _, download, *source = SCENES[name]
    destination = CACHE / name
    if destination.exists():
        if name in BLEND:
            verified_blend(name)
        if name in POLY_HAVEN:
            verified_usd(name)
        return destination
    CACHE.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=CACHE, prefix=".unfinished-") as scratch:
        download(Path(scratch), *source).rename(destination)
    return destination


def main(arguments=None):
    parser = argparse.ArgumentParser(description="Download the test scenes that are too big for the repository.")
    parser.add_argument("names", nargs="*", metavar="NAME", help="one of: " + ", ".join(SCENES))
    names = parser.parse_args(arguments).names
    unknown = [name for name in names if name not in SCENES]
    if unknown:
        parser.error(f"unknown scene: {', '.join(unknown)}")
    if not names:
        for name, (summary, *_) in SCENES.items():
            print(f"{'here' if (CACHE / name).exists() else 'not here':9} {name:13} {summary}")
    for name in names:
        print(fetch(name))
    return 0


if __name__ == "__main__":
    sys.exit(main())
