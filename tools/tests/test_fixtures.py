import contextlib
import hashlib
import io
import json
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest
from unittest import mock
import zipfile


ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "tools"))
import fixtures  # noqa: E402


class RecordedScenes(unittest.TestCase):
    """The copied USD scenes stay exactly what their publishers released."""

    folder = ROOT / "fixtures/usd"
    sources = json.loads((folder / "provenance.json").read_text(encoding="utf-8"))["sources"]

    def test_every_recorded_file_is_unchanged(self):
        for source in self.sources:
            for file in source["files"]:
                path = self.folder / source["folder"] / file["path"]
                with self.subTest(path=path.relative_to(ROOT)):
                    data = path.read_bytes()
                    self.assertEqual((len(data), hashlib.sha256(data).hexdigest()), (file["bytes"], file["sha256"]))

    def test_every_copied_file_is_recorded(self):
        for source in self.sources:
            root = self.folder / source["folder"]
            found = {path.relative_to(root).as_posix() for path in root.rglob("*") if path.is_file()}
            self.assertEqual(found, {file["path"] for file in source["files"]}, source["folder"])

    def test_every_folder_is_ours_or_has_a_source(self):
        found = {path.name for path in self.folder.iterdir() if path.is_dir()}
        self.assertEqual(found, {"n3"} | {source["folder"] for source in self.sources})


class Downloads(unittest.TestCase):
    def setUp(self):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.temporary = Path(directory.name)
        self.cache = self.temporary / "cache"
        self.replace(mock.patch.object(fixtures, "CACHE", self.cache))

    def replace(self, patch):
        patch.start()
        self.addCleanup(patch.stop)

    def offer(self, *source):
        self.replace(mock.patch.dict(fixtures.SCENES, {"scene": ("", *source)}, clear=True))

    def archive(self):
        path = self.temporary / "scene.zip"
        with zipfile.ZipFile(path, "w") as archive:
            archive.writestr("Scene/scene.usda", "#usda 1.0\n")
        return path, hashlib.sha256(path.read_bytes()).hexdigest()

    def test_poly_haven_sources_are_complete_pointers(self):
        self.assertEqual(set(fixtures.POLY_HAVEN), {"ship_pinnace", "fern_02", "potted_plant_02", "dandelion_01"})
        for name, source in fixtures.POLY_HAVEN.items():
            self.assertEqual(source["page"], "https://polyhaven.com/a/" + name)
            self.assertEqual(source["license"], "CC0-1.0")
            self.assertTrue(source["credit"])
            self.assertIn(source["scene"], source["files"])
            self.assertTrue(any(p.startswith("textures/") for p in source["files"]))
            for path, record in source["files"].items():
                self.assertFalse(Path(path).is_absolute() or ".." in Path(path).parts)
                self.assertTrue(record["url"].startswith("https://dl.polyhaven.org/file/ph-assets/Models/"))
                self.assertGreater(record["bytes"], 0)
                self.assertRegex(record["sha256"], r"^[0-9a-f]{64}$")

    def test_a_layer_and_its_textures_are_verified_together(self):
        files = {}
        for name, data in [("root.usda", b"#usda 1.0"), ("textures/tile.png", b"tile")]:
            path = self.temporary / Path(name).name
            path.write_bytes(data)
            files[name] = {"url": path.as_uri(), "bytes": len(data), "sha256": hashlib.sha256(data).hexdigest()}
        source = {"scene": "root.usda", "files": files}
        self.offer(fixtures.from_files, source)
        self.replace(mock.patch.dict(fixtures.POLY_HAVEN, {"scene": source}))
        root = fixtures.fetch("scene")
        self.assertEqual(fixtures.verified_usd("scene"), root / "root.usda")
        (root / "textures/tile.png").write_bytes(b"Tile")
        for check in fixtures.verified_usd, fixtures.fetch:
            with self.assertRaisesRegex(ValueError, "SHA-256 mismatch"):
                check("scene")

    def test_archive_is_unpacked_and_removed(self):
        path, digest = self.archive()
        self.offer(fixtures.from_zip, path.as_uri(), digest)
        scene = fixtures.fetch("scene")
        self.assertEqual((scene / "Scene/scene.usda").read_text(), "#usda 1.0\n")
        self.assertEqual([path.name for path in self.cache.iterdir()], ["scene"])

    def test_unexpected_archive_leaves_nothing(self):
        path, _ = self.archive()
        self.offer(fixtures.from_zip, path.as_uri(), "0" * 64)
        with self.assertRaisesRegex(ValueError, "not the recorded file"):
            fixtures.fetch("scene")
        self.assertEqual(list(self.cache.iterdir()), [])

    def test_git_brings_one_folder_of_the_pinned_commit(self):
        upstream = self.temporary / "upstream"
        git = ["git", "-C", str(upstream), "-c", "user.name=test", "-c", "user.email=test@localhost"]
        subprocess.run(["git", "init", "--quiet", str(upstream)], check=True)
        for name in ("wanted", "other"):
            (upstream / name).mkdir()
            (upstream / name / "scene.usda").write_text("pinned")
        commit = ["commit", "--quiet", "--no-verify", "--no-gpg-sign", "--all", "--message", "scene"]
        subprocess.run([*git, "add", "."], check=True)
        subprocess.run([*git, *commit], check=True)
        pinned = subprocess.check_output([*git, "rev-parse", "HEAD"], text=True).strip()
        (upstream / "wanted/scene.usda").write_text("later")
        subprocess.run([*git, *commit], check=True)
        for option in ("allowFilter", "allowAnySHA1InWant"):
            subprocess.run([*git, "config", f"uploadpack.{option}", "true"], check=True)

        self.offer(fixtures.from_git, upstream.as_uri(), pinned, "wanted")
        scene = fixtures.fetch("scene")
        self.assertEqual([path.name for path in scene.iterdir()], ["scene.usda"])
        self.assertEqual((scene / "scene.usda").read_text(), "pinned")
        self.assertEqual([path.name for path in self.cache.iterdir()], ["scene"])

    def test_scene_that_is_here_is_not_downloaded_again(self):
        self.offer(mock.Mock(side_effect=AssertionError("downloaded again")))
        (self.cache / "scene").mkdir(parents=True)
        self.assertEqual(fixtures.fetch("scene"), self.cache / "scene")

    def test_list_says_what_is_here(self):
        (self.cache / "chess-set").mkdir(parents=True)
        output = io.StringIO()
        with contextlib.redirect_stdout(output):
            self.assertEqual(fixtures.main([]), 0)
        self.assertRegex(output.getvalue(), r"(?m)^here +chess-set ")
        self.assertRegex(output.getvalue(), r"(?m)^not here +jungle-ruins ")


if __name__ == "__main__":
    unittest.main()
