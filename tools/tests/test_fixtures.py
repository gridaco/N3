import contextlib
import hashlib
import io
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
