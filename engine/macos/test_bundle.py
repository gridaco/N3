"""Packaging invariants that can be checked without a developer identity or GPU."""

from pathlib import Path
import subprocess
import tempfile
import unittest
from unittest.mock import call, patch

from . import bundle, macho, notarize, verify


class Samples(unittest.TestCase):
    def test_a_moved_folder_must_keep_every_notice_and_definition(self):
        with tempfile.TemporaryDirectory() as temporary:
            source, moved = (Path(temporary) / name for name in ("original", "moved"))
            source.mkdir()
            moved.mkdir()
            (source / "NOTICE").write_text("original")
            with self.assertRaisesRegex(ValueError, "missing files.*NOTICE"):
                verify.same_files(source, moved)
            (moved / "NOTICE").write_text("truncated")
            with self.assertRaisesRegex(ValueError, "changed file.*NOTICE"):
                verify.same_files(source, moved)
            (moved / "NOTICE").write_text("original")
            verify.same_files(source, moved)
            (moved / "extra").write_text("new")
            with self.assertRaisesRegex(ValueError, "unexpected.*extra"):
                verify.same_files(source, moved)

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
    def test_intel_needs_its_device_modules_even_on_a_mac_that_cannot_use_them(self):
        with tempfile.TemporaryDirectory() as temporary:
            contents = Path(temporary).resolve()
            folder = contents / "Frameworks/oidn/lib"
            folder.mkdir(parents=True)
            version = bundle.get_intel.VERSION
            for part in ("", "_core", "_device_cpu"):
                (folder / f"libOpenImageDenoise{part}.{version}.dylib").touch()
            (folder / "libOpenImageDenoise.dylib").symlink_to(f"libOpenImageDenoise.{version}.dylib")
            with self.assertRaisesRegex(FileNotFoundError, "device_metal"):
                bundle.check_intel(contents)
            (folder / f"libOpenImageDenoise_device_metal.{version}.dylib").touch()
            bundle.check_intel(contents)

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
    def test_rebuilding_replaces_the_entire_previous_app_and_only_that_app(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            previous = root / "build/N3.app"
            previous.mkdir(parents=True)
            (previous / "stale").write_text("retired")
            other = root / "build/other"
            other.write_text("keep")
            destination = root / bundle.BUILD.relative_to(bundle.ROOT)
            cargo = {"packages": [{"name": "n3-viewer", "version": "0.1.0"}]}

            def stage(app, metadata):
                app.mkdir()
                (app / "marker").write_text("viewer")

            with patch.object(bundle, "BUILD", destination), patch.object(bundle, "metadata", return_value=cargo):
                with patch.object(bundle, "stage", stage), patch.object(bundle, "sign"), patch("builtins.print"):
                    bundle.main()
                    bundle.main()
            self.assertFalse((previous / "stale").exists())
            self.assertEqual(other.read_text(), "keep")
            self.assertEqual(list(destination.glob("*.app")), [previous])
            self.assertEqual((root / "build/N3.app/marker").read_text(), "viewer")
            self.assertTrue((root / "build/N3-0.1.0-macOS-arm64.zip").is_file())

    def test_both_the_ticket_and_gatekeeper_must_accept_the_app(self):
        app = Path("Viewer.app")
        with patch.object(subprocess, "run") as run:
            notarize.check_ticket(app)
        self.assertEqual(run.call_args_list, [
            call(["xcrun", "stapler", "validate", app], check=True),
            call(["spctl", "--assess", "--type", "execute", app], check=True),
        ])

    def test_a_ticket_failure_after_unpacking_keeps_the_submitted_archive(self):
        with tempfile.TemporaryDirectory() as temporary:
            archive = Path(temporary) / "viewer.zip"
            archive.write_bytes(b"submitted")
            app = Path(temporary) / "staged" / bundle.APP
            app.mkdir(parents=True)
            (app / "sample").write_bytes(b"stapled")

            def reject(moved):
                self.assertNotEqual(moved, app)
                self.assertEqual((moved / "sample").read_bytes(), b"stapled")
                raise subprocess.CalledProcessError(1, "stapler")

            with patch.object(verify, "verify") as check, patch.object(notarize, "require_developer_id") as signed:
                with patch.object(notarize, "check_ticket", side_effect=reject) as ticket:
                    with self.assertRaises(subprocess.CalledProcessError):
                        notarize.replace_archive(app, archive, {})
                check.assert_called_once_with(app.parent / archive.name, {}, True)
                signed.assert_called_once_with(ticket.call_args.args[0])
            self.assertEqual(archive.read_bytes(), b"submitted")

    def test_no_submission_with_an_ad_hoc_signature(self):
        signature = subprocess.CompletedProcess([], 0, stderr="Signature=adhoc")
        with patch.object(subprocess, "run", return_value=signature), self.assertRaisesRegex(ValueError, "Developer ID"):
            notarize.require_developer_id("Viewer.app")

    def test_a_successful_command_can_report_a_rejected_submission(self):
        with patch.object(subprocess, "check_output", return_value=b'{"status":"Invalid","id":"example"}'):
            with self.assertRaisesRegex(ValueError, "did not accept"):
                notarize.submit("viewer.zip", "profile")
