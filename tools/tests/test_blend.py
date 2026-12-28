"""Tiny offline inputs exercise the same preflight and loss attribution as the demos."""

from contextlib import redirect_stderr, redirect_stdout
import hashlib
import io
import json
from pathlib import Path
import sys
import tempfile
import unittest
from unittest import mock
import zipfile

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "engine"))
from compare.blend import __main__ as runner  # noqa: E402
from compare.blend.findings import check_outputs, flowers, study  # noqa: E402
from compare.blend.report import trace  # noqa: E402
from compare.blend.run import source_file  # noqa: E402
from tools import fixtures  # noqa: E402


class BlenderInputs(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.root = Path(temporary.name)
        for patch in (mock.patch.object(fixtures, "CACHE", self.root / "inputs"),
                      mock.patch.object(runner, "OUTPUT", self.root / "reports")):
            patch.start()
            self.addCleanup(patch.stop)

    def test_default_set_never_visits_the_large_scenes(self):
        small = {"blend-classroom", "blend-flowers", "blend-fur", "blend-pudding"}
        self.assertEqual(set(fixtures.BLEND) - small, {"blend-overgrown", "blend-charge", "blend-dogwalk"})
        for name, pin in fixtures.BLEND.items():
            self.assertEqual(pin["large"], name not in small)
            self.assertRegex(pin["sha256"], r"^[a-f0-9]{64}$")
            self.assertGreater(pin["bytes"], 0)
            self.assertTrue(pin["page"] and pin["credit"] and pin["license"] and pin["frames"] and pin["scene"])
            self.assertEqual(bool(pin["member"]), pin["url"].endswith(".zip"))
        errors = io.StringIO()
        with mock.patch.object(runner, "prepare") as build, mock.patch.object(fixtures, "fetch") as fetch:
            with redirect_stdout(io.StringIO()), redirect_stderr(errors):
                self.assertEqual(runner.main([]), 1)
            fetch.assert_not_called()
            build.assert_not_called()
        self.assertEqual({p.name for p in runner.OUTPUT.iterdir()}, small)
        for name in small:
            self.assertIn(name, errors.getvalue())

    def test_generated_controls_do_not_need_downloads(self):
        with mock.patch.object(fixtures, "verified_blend") as verify, \
                mock.patch.object(runner, "prepare", return_value=(None, None)), \
                mock.patch.object(runner, "qualify") as run, mock.patch.object(runner, "inspect"), \
                redirect_stdout(io.StringIO()):
            self.assertEqual(runner.main(["control", "control-tiles", "control-materials"]), 0)
            verify.assert_not_called()
            self.assertEqual(run.call_count, 3)
            for call in run.call_args_list:
                job = call.args[1]["input"]
                self.assertTrue(job["three_way"])
                self.assertEqual((job["size"], job["frames"], job["samples"]), ((640, 360), [1], 64))
                self.assertIsNone(call.args[2])

    def test_first_download_reuse_and_tampering(self):
        raw = self.root / "demo.blend"
        raw.write_bytes(b"abcd")
        pin = dict(url=raw.as_uri(), sha256=hashlib.sha256(b"abcd").hexdigest(), bytes=4)
        scene = ("demo", fixtures.from_blend, pin)
        with mock.patch.dict(fixtures.BLEND, {"demo": pin}), mock.patch.dict(fixtures.SCENES, {"demo": scene}):
            raw.write_bytes(b"ABCD")
            with self.assertRaisesRegex(ValueError, "not the recorded file"):
                fixtures.fetch("demo")
            self.assertFalse((fixtures.CACHE / "demo").exists())
            # Replace a stale, full-length partial instead of resuming past EOF.
            (fixtures.CACHE / (pin["sha256"][:16] + ".part")).write_bytes(b"ABCD")
            raw.write_bytes(b"abcd")
            destination = fixtures.fetch("demo")
            raw.unlink()
            with mock.patch.object(fixtures, "run", side_effect=AssertionError("unexpected transfer")):
                self.assertEqual(fixtures.fetch("demo"), destination)
                cached = fixtures.verified_blend("demo")
                self.assertEqual(cached.read_bytes(), b"abcd")
                for wrong in (b"abcd!", b"dcba"):
                    cached.write_bytes(wrong)
                    for check in (fixtures.verified_blend, fixtures.fetch):
                        with self.assertRaisesRegex(ValueError, "size or SHA-256"):
                            check("demo")

    def test_keep_archive_and_relative_libraries_together(self):
        path = self.root / "shot.zip"
        with zipfile.ZipFile(path, "w") as archive:
            archive.writestr("dir/file.blend", "shot")
            archive.writestr("dir/images/a.png", "texture")
        before = path.read_bytes()
        with source_file(path, "dir/file.blend") as file:
            self.assertEqual(file.read_text(), "shot")
            self.assertEqual((file.parent / "images/a.png").read_text(), "texture")
        self.assertFalse(file.exists())
        self.assertEqual(before, path.read_bytes())
        with self.assertRaisesRegex(ValueError, "archive has no"), source_file(path, "bad.blend"):
            pass
        with zipfile.ZipFile(path, "a") as archive:
            archive.writestr("../outside", "bad")
        with self.assertRaisesRegex(ValueError, "unexpected archive path"), source_file(path, "dir/file.blend"):
            pass

    def test_failed_scene_keeps_evidence_and_cannot_stop_the_next(self):
        def run(folder, report, *_):
            (folder / "evidence").write_text("captured")
            if report["input"]["id"] == "blend-flowers":
                raise ValueError("broken")

        def get(name):
            return json.loads((runner.OUTPUT / name / "report.json").read_text())

        with mock.patch.object(fixtures, "verified_blend", return_value=self.root), \
                mock.patch.object(runner, "prepare", return_value=(None, None)), \
                mock.patch.object(runner, "qualify", run), mock.patch.object(runner, "inspect"), \
                redirect_stdout(io.StringIO()), redirect_stderr(io.StringIO()):
            self.assertEqual(runner.main(["blend-flowers", "blend-fur"]), 1)
            failed = get("blend-flowers")
            self.assertEqual(failed["status"], "incomplete")
            self.assertIn("broken", failed["errors"][0])
            self.assertTrue((runner.OUTPUT / "blend-flowers" / failed["evidence"] / "evidence").is_file())
            previous = get("blend-fur")
            self.assertEqual(previous["status"], "measured")
            self.assertEqual(runner.main(["blend-fur"]), 0)
            self.assertNotEqual(previous["evidence"], get("blend-fur")["evidence"])


class LossAttribution(unittest.TestCase):
    def test_hidden_guide_omission_and_unsupported_strand_are_distinct(self):
        source = {"objects": {"Fur": {"type": "CURVES"}}}
        scene = {"diagnostics": {"/Strands": ["unsupported basisCurves"]}, "surfaces": {}}
        usd = {"subjects": {}, "materials": {}}
        evaluated = {"objects": {}}

        def check():
            return trace("Fur", 1, source, evaluated, usd, scene, {})

        self.assertEqual(check()["first_geometry_change"], "source evaluation")
        evaluated["objects"]["Fur"] = {"strands": 1}
        self.assertEqual(check()["first_geometry_change"], "USD export")
        usd["subjects"]["Fur"] = {"/Strands": {"material": "/Hair", "strands": 1}}
        self.assertEqual(check()["first_geometry_change"], "N3 import")
        self.assertEqual(check()["paths"]["/Strands"]["n3"]["geometry_notes"], ["unsupported basisCurves"])
        scene["surfaces"]["/Strands"] = {"objects": 1}
        scene["material_shaders"] = {"/Hair": "UsdPreviewSurface"}
        usd["materials"]["/Hair"] = {"outputs": {"mtlx": "ND_surface", "universal": "UsdPreviewSurface"}}
        self.assertIsNone(check()["first_geometry_change"])
        self.assertEqual(check()["paths"]["/Strands"]["n3"]["first_change"], "N3 shading")

    def test_a_window_needs_both_a_zero_mask_and_a_hit_to_report_blocked_light(self):
        window = {"binding": {}, "usd": {"material": "/Portal"}, "n3": {"shader": None, "material_notes": []}}
        report = {
            "input": {"id": "blend-classroom", "three_way": True},
            "subjects": {"windows": {"paths": {"/Window": window}}},
            "source": {"warnings": {"restricted_expressions": [], "unsupported_nodes": []}},
            "gaps": [],
        }
        for mask, hits, blocked in (({}, 8, False), ({"mtlx": 0.5}, 8, False),
                                    ({"mtlx": 0.0}, 0, False), ({"mtlx": 0.0}, 8, True)):
            report["findings"] = []
            window["binding"]["constant_opacity"] = mask
            window["n3"]["center_hits"] = hits
            study(None, report, {"groups": {}}, {}, {}, {}, lambda *_: {})
            found = [f["path"] for f in report["findings"] if f["stage"] == "N3 shading"]
            self.assertEqual(found, ["/Window"] if blocked else [])

    def test_renderer_specific_outputs_and_sole_slot_are_independent(self):
        source = {"materials": ["Red", "Blue"], "polygon_materials": {"1": 6}}
        binding = {"blender_name": "Red", "constant_colors": {"mtlx": [1, 0, 1]}}
        mesh = {"binding": binding, "usd": {"material": "/Red", "subsets": {}}}
        subjects = {"Block": {"evaluated": source, "paths": {"/Mesh": mesh}}}
        material = {"surface_targets": ["CYCLES", "EEVEE"]}
        findings = []

        def check():
            findings.clear()
            check_outputs(subjects, {"materials": {"Red": material}}, {"materials": {"/Red": binding}},
                          lambda stage, reason, **facts: findings.append((stage, facts)))

        check()
        self.assertEqual(findings[0][1]["source"], "Blue")
        self.assertEqual(findings[1][1]["materials"]["/Red"]["exported_colors"]["mtlx"], [1, 0, 1])
        material["surface_targets"] = ["ALL"]  # A magenta color can be intentional.
        mesh["usd"]["subsets"]["paint"] = "/Blue"
        check()
        self.assertFalse(findings)

    def test_a_nested_empty_is_not_another_placement(self):
        evaluated = {"flower_placements": [["Plant.2", 0, 1, 0], ["Nested", 0, 1, 0]]}
        proto = {"references": ["/Plants/Plant_2_72"], "positioned": 0, "without_position": 1}
        instancer = {"lengths": {"positions": 0, "protoIndices": 1}, "prototypes": [proto]}
        usd = {"point_instancers": {"/Plants": instancer}, "types": {}}
        row = flowers(evaluated, usd, {"diagnostics": {}, "surfaces": {}})["/Plants"]
        self.assertEqual((row["evaluated"], row["positioned"], row["without_position"]), (1, 0, 1))
