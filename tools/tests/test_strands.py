"""No renderer or download is needed to exercise the study's acceptance checks."""

from contextlib import redirect_stderr, redirect_stdout
import io
import json
from pathlib import Path
import sys
import tempfile
import unittest
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "engine"))
from compare.blend import strands  # noqa: E402


class CheckSubjects(unittest.TestCase):
    def test_no_silent_fallback_or_invisible_leaf(self):
        name = "fern_02"
        path = "/fern_02/_materials/fern_02"
        shaders = {path: "ND_surface"}
        inventory = dict(material_shaders=shaders, surfaces={"/plant": dict(materials=[path])})
        still = dict(visible_pixels={"/plant": 2})
        check = strands.check_draw
        self.assertEqual(check(name, "", inventory, still, [still]), {"/plant": 2})
        with self.assertRaisesRegex(ValueError, "no visible leaf"):
            check(name, "", inventory, still, [dict(visible_pixels={})])
        shaders[path] = "UsdPreviewSurface"
        with self.assertRaisesRegex(ValueError, "MaterialX"):
            check(name, "", inventory, still, [])

    def test_every_rope_must_survive_each_move_and_the_other_reader(self):
        left, right = strands.ROPES
        inventory = dict(material_shaders={}, surfaces={path: dict(curves=1) for path in strands.ROPES})
        still = dict(visible_pixels={left: 8, right: 7})
        with self.assertRaisesRegex(ValueError, "no visible pixels"):
            strands.check_draw(strands.SHIP, "", inventory, still, [dict(visible_pixels={left: 1})])
        reference = dict(objects=[dict(path=left)], notes=[])
        with self.assertRaisesRegex(ValueError, "Cycles missed"):
            strands.check_reference(reference, still["visible_pixels"])
        reference["objects"].append(dict(path=right))
        strands.check_reference(reference, still["visible_pixels"])

        reference["notes"].append(dict(text="An unsupported MaterialX surface uses its USD preview."))
        with self.assertRaisesRegex(ValueError, "fallback"):
            strands.check_reference(reference, still["visible_pixels"])

    def test_both_isolated_ropes_must_shrink_without_disappearing(self):
        left, right = strands.ROPES
        cases = {"isolated": dict(visible={left: 55, right: 56}), "thin": dict(visible={left: 2, right: 3})}
        strands.check_widths(cases)
        for path, failed in [(right, 56), (left, 0)]:
            with patch.dict(cases["thin"]["visible"], {path: failed}), self.assertRaisesRegex(ValueError, "narrower rope"):
                strands.check_widths(cases)

    def test_no_sampled_subset_of_the_fur_counts_as_success(self):
        fur = dict(curves=312215, materials=["/Fiber"])
        inventory = dict(material_shaders={"/Fiber": "ND_surface"}, surfaces={strands.CATTLE: fur})
        still = dict(visible_pixels={strands.CATTLE: 1})
        strands.check_draw(strands.FUR, "fiber", inventory, still, [])
        fur["curves"] -= 1
        with self.assertRaisesRegex(ValueError, "312215"):
            strands.check_draw(strands.FUR, "fiber", inventory, still, [])

    def test_compare_light_inside_each_reader(self):
        def cells(*values):
            return [dict(mean_luminance=n) for n in values]
        self.assertEqual(strands.measure_light(cells(1, 2, 3, 5)), dict(n3=1, cycles=2))
        with self.assertRaisesRegex(ValueError, "cycles"):
            strands.measure_light(cells(1, 2, 3, 3))

    def test_missing_inputs_leave_evidence_and_do_not_stop_the_next_scene(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            with (patch.object(strands, "OUTPUT", root), patch.object(strands, "prepare", return_value=(None, None)),
                  patch.object(strands.fixtures, "CACHE", root / "empty"), redirect_stdout(io.StringIO()),
                  redirect_stderr(io.StringIO())):
                self.assertEqual(strands.main([]), 1)
            run, = (root / "strands").iterdir()
            self.assertEqual(json.loads((run / "status.json").read_text()),
                             dict.fromkeys([*strands.LEAVES, strands.SHIP], "incomplete"))
            self.assertFalse((run / strands.FUR).exists())
            self.assertTrue((run / strands.SHIP / "failure.log").is_file())
