"""Check the supported clients, the static site and the frozen editor record."""

import hashlib
from html.parser import HTMLParser
import json
from pathlib import Path
import re
import subprocess
import tempfile
import unittest

from tools import pages


ROOT = pages.ROOT
ENGINE = ROOT / "engine"


class Product(unittest.TestCase):
    def test_one_workspace_and_one_renderer_dependency(self):
        result = subprocess.check_output(
            ["cargo", "metadata", "--locked", "--no-deps", "--format-version=1"], cwd=ENGINE,
        )
        metadata = json.loads(result)
        packages = {p["name"]: p for p in metadata["packages"]}
        self.assertEqual(Path(metadata["workspace_root"]).resolve(), ENGINE)
        tracked = subprocess.check_output(["git", "ls-files", "-z"], cwd=ROOT).decode().split("\0")
        manifests = {str(Path(p["manifest_path"]).relative_to(ENGINE)) for p in packages.values()}
        self.assertEqual(
            {path for path in tracked if Path(path).name == "Cargo.toml"},
            {"engine/Cargo.toml"} | {"engine/" + name for name in manifests},
        )
        executables = {t["name"] for p in packages.values() for t in p["targets"] if "bin" in t["kind"]}
        self.assertEqual(executables, {"n3-viewer", "n3-compare"})
        clients = {"n3-viewer", "n3-usdview", "n3-compare", "n3-hydra", "n3-live"}
        self.assertEqual(set(packages), clients | {"n3-render", "n3-denoise"})
        for name in clients:
            deps = [dep for dep in packages[name]["dependencies"] if dep["kind"] is None]
            renderer, = [dep for dep in deps if dep["name"] == "n3-render"]
            self.assertEqual(Path(renderer["path"]).resolve(), ENGINE / "render", name)
        other = {d["name"] for d in packages["n3-render"]["dependencies"]}
        self.assertFalse(other & (set(packages) | {"egui", "winit"}))
        self.assertEqual((ENGINE / "Cargo.lock").read_text().splitlines().count('name = "wgpu"'), 1)

    def test_host_shaders_only_composite_the_picture(self):
        # Review each new pass. The three shaders use N3 color, depth or coverage,
        # or draw the UI. Denoiser tests supply their own synthetic input.
        hosts = ["viewer", "usdview", "hydra", "compare", "live"]
        shaders, pipelines = set(), set()
        for host in hosts:
            for path in (ENGINE / host).rglob("*.wgsl"):
                shaders.add(path.relative_to(ENGINE).as_posix())
            for path in (ENGINE / host).rglob("*.rs"):
                if re.search(r"\bcreate_(render|compute)_pipeline\s*\(", path.read_text()):
                    pipelines.add(path.relative_to(ENGINE).as_posix())
        self.assertEqual(shaders, {"viewer/src/interface.wgsl", "viewer/src/screen.wgsl", "usdview/src/handover.wgsl"})
        self.assertEqual(pipelines, {"viewer/src/interface.rs", "viewer/src/canvas.rs", "usdview/src/handover.rs"})

    def test_the_editor_guide_still_matches_the_original_receipt(self):
        guide = ROOT / "docs/guide"
        receipt = ROOT / "docs/baselines/linux-vulkan-lavapipe.json"
        self.assertEqual(hashlib.sha256(receipt.read_bytes()).hexdigest(),
                         "5317ad8dbfaac2c1bd7dbeb5573be17a3fd3971e7b0a205add1799279ae0e032")
        files = sorted(p for p in guide.rglob("*") if p.is_file() and p.name != ".DS_Store")
        # The original digest frames every path and file, in lexical order.
        digest = hashlib.sha256(b"n3 canonical guide v1\0")
        digest.update(len(files).to_bytes(8, "big"))
        for path in files:
            for data in (path.relative_to(guide).as_posix().encode(), path.read_bytes()):
                digest.update(len(data).to_bytes(8, "big"))
                digest.update(data)
        self.assertEqual(digest.hexdigest(), json.loads(receipt.read_bytes())["canonical_guide_sha256"])

    def test_pages_replaces_a_previous_demo_and_serves_only_static_files(self):
        with tempfile.TemporaryDirectory() as tmp:
            site = Path(tmp) / "pages"
            (site / "pkg").mkdir(parents=True)
            (site / "pkg/n3_bg.wasm").touch()
            (site / "demo.js").touch()
            pages.build(site)
            expected = {"site.css", "index.html", "artwork.webp", "n3.svg"}
            self.assertEqual({p.name for p in site.iterdir()}, expected)
            self.assertTrue(all(p.is_file() and p.stat().st_size for p in site.iterdir()))
            tags = []
            parser = HTMLParser()
            parser.handle_starttag = lambda tag, attrs: tags.append((tag, dict(attrs)))
            parser.feed((site / "index.html").read_text())
            self.assertFalse({"script", "canvas", "iframe", "object", "embed"} & {tag for tag, _ in tags})
            links = {a["href"] for tag, a in tags if tag == "a"}
            self.assertIn("https://github.com/gridaco/n3#build-from-source", links)
            self.assertIn("https://github.com/gridaco/n3/blob/main/docs/inspector.md", links)
            for tag, attrs in tags:
                for attr in ("href", "src"):
                    if attr in attrs and tag != "a":
                        self.assertTrue((site / attrs[attr]).is_file(), attrs[attr])
