"""Put the Blender that draws the reference pictures into .cache/engine/.

    python3 engine/compare/get_blender.py

Every reference picture comes from this one version, so a picture drawn today and
one drawn next month can be compared. A Blender that is installed on this Mac is
neither used nor touched. Does nothing when the pinned version is already here.
"""

import hashlib
from pathlib import Path
import subprocess
import sys
import tempfile


VERSION = "5.3.1"
URL = f"https://download.blender.org/release/Blender5.3/blender-{VERSION}-macos-arm64.dmg"
# The publisher's own number, from blender-5.3.1.sha256 beside the download.
SHA256 = "06033f8b57a87dc29cd93ad0046cb9b8aabfdcc7f03414bf31d652670da7288f"

CACHE = Path(__file__).resolve().parents[2] / ".cache/engine"


def run(*command):
    subprocess.run([str(part) for part in command], check=True)


def sha256(path):
    digest = hashlib.sha256()
    with path.open("rb") as file:
        while block := file.read(1 << 20):
            digest.update(block)
    return digest.hexdigest()


def download(url, expected, folder):
    """Fetch a file and check it. An interrupted download continues where it stopped."""
    finished = folder / url.rsplit("/", 1)[1]
    if finished.exists() and sha256(finished) == expected:
        return finished
    folder.mkdir(parents=True, exist_ok=True)
    part = finished.with_name(finished.name + ".part")
    run("curl", "--fail", "--location", "--continue-at", "-", "--output", part, url)
    if sha256(part) != expected:
        part.unlink()
        raise ValueError(f"{url} is not the recorded file; the download was removed")
    return part.rename(finished)


def copy_app(image, destination):
    """Copy Blender.app out of a disk image. An interrupted copy leaves nothing that looks finished."""
    with tempfile.TemporaryDirectory(dir=destination.parent, prefix=".unfinished-") as scratch:
        volume, copy = Path(scratch) / "volume", Path(scratch) / "copy"
        volume.mkdir()
        run("hdiutil", "attach", "-quiet", "-readonly", "-nobrowse", "-noautoopen", "-mountpoint", volume, image)
        try:
            run("ditto", volume / "Blender.app", copy / "Blender.app")
        finally:
            run("hdiutil", "detach", "-quiet", volume)
        copy.rename(destination)


def main():
    destination = CACHE / f"blender-{VERSION}"
    if not destination.exists():
        copy_app(download(URL, SHA256, CACHE / "downloads"), destination)
    print(destination / "Blender.app/Contents/MacOS/Blender")
    return 0


if __name__ == "__main__":
    sys.exit(main())
