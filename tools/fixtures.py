"""Download the test scenes that are too big for the repository.

    fixtures.py            list them
    fixtures.py NAME ...   download into .cache/fixtures/NAME

A scene appears under its name only when it is complete, so an interrupted run
leaves nothing that looks finished. Every source is pinned: Git checks files
against a commit, an archive is checked against its SHA-256.
"""

import argparse
import hashlib
from pathlib import Path
import subprocess
import sys
import tempfile


ROOT = Path(__file__).resolve().parents[1]
CACHE = ROOT / ".cache/fixtures"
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


def from_zip(scratch, url, expected):
    """Download an archive, check it and return its contents.

    The archive stays beside the finished scenes until it is unpacked, so a
    broken download of several gigabytes can continue where it stopped.
    """
    archive = CACHE / f"{expected[:16]}.zip"
    if not archive.exists() or sha256(archive) != expected:
        run("curl", "--fail", "--location", "--continue-at", "-", "--output", archive, url)
        if sha256(archive) != expected:
            archive.unlink()
            raise ValueError(f"{url} is not the recorded file; the download was removed")
    contents = scratch / "contents"
    run("unzip", "-q", archive, "-d", contents)
    archive.unlink()
    return contents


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


def fetch(name):
    """Download one scene unless it is already here."""
    _, download, *source = SCENES[name]
    destination = CACHE / name
    if destination.exists():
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
