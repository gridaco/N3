"""What openusd.py does around the build itself. Runs with any Python 3:

    python3 -m unittest engine/hydra/test_openusd.py
"""

from functools import partial
from http.server import HTTPServer, SimpleHTTPRequestHandler
from pathlib import Path
import subprocess
import sys
import tempfile
import threading
import unittest
from unittest.mock import patch

sys.dont_write_bytecode = True
sys.path.insert(0, str(Path(__file__).resolve().parent))

import openusd  # noqa: E402


# The checksum of the three letters, from the standard that defines SHA-256.
ABC = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"


class Folder(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.folder = Path(temporary.name)


class Handler(SimpleHTTPRequestHandler):
    """Always sends whole files, as GitHub does for its archives."""

    def log_message(self, *_):
        pass


class Downloads(Folder):
    def setUp(self):
        super().setUp()
        self.new = self.folder / "new"
        server = HTTPServer(("127.0.0.1", 0), partial(Handler, directory=str(self.folder)))
        self.addCleanup(server.server_close)
        self.addCleanup(server.shutdown)
        self.url = f"http://127.0.0.1:{server.server_port}/served.zip"
        threading.Thread(target=server.serve_forever, daemon=True).start()

    def fetch(self, content):
        """Download what a server on this machine offers."""
        (self.folder / "served.zip").write_bytes(content)
        with patch.object(openusd, "run", partial(openusd.run, stderr=subprocess.DEVNULL)):
            openusd.download(self.url, ABC, self.new / "file.zip")

    def test_a_file_is_fetched_once(self):
        self.fetch(b"abc")
        self.assertEqual((self.new / "file.zip").read_bytes(), b"abc")
        self.fetch(b"something else")  # would be refused, but nobody asks for it
        self.assertEqual((self.new / "file.zip").read_bytes(), b"abc")

    def test_a_wrong_file_is_removed(self):
        with self.assertRaisesRegex(ValueError, "not the recorded file"):
            self.fetch(b"something else")
        self.assertEqual(list(self.new.iterdir()), [])

    def test_an_interrupted_download_starts_again(self):
        self.new.mkdir()
        (self.new / "file.zip.part").write_bytes(b"a")
        self.fetch(b"abc")
        self.assertEqual((self.new / "file.zip").read_bytes(), b"abc")

    def test_every_archive_is_pinned(self):
        for url, checksum, _ in openusd.ARCHIVES:
            self.assertTrue(url.startswith("https://"), url)
            self.assertRegex(checksum, r"\A[0-9a-f]{64}\Z")


class Archives(Folder):
    def test_the_one_folder_inside_gets_its_new_name(self):
        (self.folder / "OpenUSD-1").mkdir()
        (self.folder / "OpenUSD-1/README").write_text("hello")
        archive, source = self.folder / "a.tar.gz", self.folder / "src/here"
        subprocess.run(["tar", "-czf", archive, "-C", self.folder, "OpenUSD-1"], check=True)
        openusd.unpack(archive, source)
        self.assertEqual((source / "README").read_text(), "hello")
        self.assertEqual(list(source.parent.iterdir()), [source])

        # What is there already stays as it is.
        (source / "README").write_text("changed")
        openusd.unpack(archive, source)
        self.assertEqual((source / "README").read_text(), "changed")


class Building(unittest.TestCase):
    def test_the_command(self):
        command = [str(part) for part in openusd.build_command(3)]
        self.assertEqual(command[1:3], [str(openusd.SOURCE / "build_scripts/build_usd.py"), str(openusd.DESTINATION)])
        self.assertEqual(command[command.index("-j") + 1], "3")
        cmake = "USD,-DPXR_ENABLE_GL_SUPPORT=OFF -DPXR_ENABLE_METAL_SUPPORT=OFF -DPXR_BUILD_EXEC=OFF"
        self.assertEqual(command[command.index("--build-args") + 1], cmake)

    def test_a_finished_build_is_left_alone(self):
        with patch.object(openusd, "is_finished", return_value=True), patch.object(openusd, "run") as run:
            with patch("sys.argv", ["openusd.py"]), patch("builtins.print"):
                self.assertEqual(openusd.main(), 0)
        run.assert_not_called()


if __name__ == "__main__":
    unittest.main()
