"""Publish a small static page, never the contents of a previous web build."""

from pathlib import Path
import shutil
import tempfile


ROOT = Path(__file__).resolve().parents[1]
FILES = {
    "index.html": "site/index.html",
    "site.css": "site/site.css",
    "n3.svg": "assets/logo/n3-logo-01-crisp.svg",
    "artwork.webp": "docs/pictures/artwork.webp",
}


def build(destination):
    destination.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=destination.parent) as work:
        stage = Path(work) / "site"
        stage.mkdir()
        for name, source in FILES.items():
            shutil.copyfile(ROOT / source, stage / name)
        if destination.exists():
            destination.rename(Path(work) / "previous")
        stage.rename(destination)


if __name__ == "__main__":
    build(ROOT / "build/pages")
