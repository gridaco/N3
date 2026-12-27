"""Packaging invariants that can be checked without a developer identity or GPU."""

from pathlib import Path
import subprocess
import tempfile
import unittest
from unittest.mock import patch

from . import bundle, macho, notarize


class Samples(unittest.TestCase):
    def test_only_the_two_scenes_and_their_dependencies_are_shipped(self):
        with tempfile.TemporaryDirectory() as temporary:
            folder = Path(temporary) / "Scenes"
            bundle.copy_scenes(folder)
            files = {str(f.relative_to(folder)) for f in folder.rglob("*") if f.is_file()}
            self.assertEqual(files, bundle.FILES)

    def test_new_or_external_files_require_review(self):
        with tempfile.TemporaryDirectory() as temporary:
            folder = Path(temporary).resolve()
            (folder / "room-moves.usda").write_text("#usda 1.0\n( subLayers = [@../another.usda@] )")
            with patch.object(bundle, "SCENES", folder), self.assertRaisesRegex(ValueError, "another.usda"):
                bundle.copy_scenes(folder / "copy")


class Libraries(unittest.TestCase):
    def test_load_commands_keep_spaces_and_distinguish_ids_from_links(self):
        commands = """library:
Load command 0
          cmd LC_ID_DYLIB
         name /old ID.dylib (offset 24)
Load command 1
          cmd LC_RPATH
         path /My SDK/lib (offset 12)
Load command 2
          cmd LC_LOAD_DYLIB
         name /My SDK/lib/needed.dylib (offset 24)
Load command 3
          cmd LC_LOAD_WEAK_DYLIB
         name /usr/lib/libSystem.B.dylib (offset 24)
Load command 4
          cmd LC_BUILD_VERSION
        minos 15.2
"""
        with patch.object(macho, "output", return_value=commands):
            self.assertEqual(macho.links("library"), (["/My SDK/lib/needed.dylib"], ["/My SDK/lib"], (15, 2)))

    def test_an_alias_may_not_resolve_into_the_build_tree(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary).resolve()
            contents = root / "Contents"
            contents.mkdir()
            (root / "outside").touch()
            (contents / "library").symlink_to("../outside")
            with self.assertRaisesRegex(ValueError, "leaves the app"):
                macho.inspect(contents)


class Distribution(unittest.TestCase):
    def test_no_submission_with_an_ad_hoc_signature(self):
        signature = subprocess.CompletedProcess([], 0, stderr="Signature=adhoc")
        with patch.object(subprocess, "run", return_value=signature), self.assertRaisesRegex(ValueError, "Developer ID"):
            notarize.require_developer_id("Viewer.app")

    def test_a_successful_command_can_report_a_rejected_submission(self):
        with patch.object(subprocess, "check_output", return_value=b'{"status":"Invalid","id":"example"}'):
            with self.assertRaisesRegex(ValueError, "did not accept"):
                notarize.submit("viewer.zip", "profile")
