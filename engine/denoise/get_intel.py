"""Put Intel's Open Image Denoise into .cache/engine/.

    python3 engine/denoise/get_intel.py

It is Intel's own release for Macs, whole, with its license files in `doc/`. The program
loads it while it runs. Does nothing when the pinned version is already here.
"""

import hashlib
from pathlib import Path
import subprocess
import sys
import tempfile


VERSION = "2.5.1"
NAME = f"oidn-{VERSION}.arm64.macos"
URL = f"https://github.com/RenderKit/oidn/releases/download/v{VERSION}/{NAME}.tar.gz"
# GitHub's own number for the file, listed beside it on the page of the release.
SHA256 = "98e0aca8e7ab69e9f4f0191582a500fd8b0d9085d68662f18ab6469e934a6efd"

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


def unpack(archive, destination):
    """Unpack the release. An interrupted run leaves nothing that looks finished."""
    destination.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=destination.parent, prefix=".unfinished-") as scratch:
        run("tar", "-xzf", archive, "-C", scratch)
        (Path(scratch) / NAME).rename(destination)


def main():
    destination = CACHE / "oidn" / VERSION
    if not destination.exists():
        unpack(download(URL, SHA256, CACHE / "downloads"), destination)
    print(destination)
    return 0


if __name__ == "__main__":
    sys.exit(main())
