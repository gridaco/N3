"""Checks the camera overlays and the handling of failing window comparisons."""

import io
import json
import os
from pathlib import Path
import subprocess
import tempfile
import unittest
from unittest.mock import patch

from compare import turns


class Turns(unittest.TestCase):
    def test_original_camera_at_the_middle(self):
        with tempfile.TemporaryDirectory() as temporary:
            folder = Path(temporary) / "stages"
            with patch.object(turns, "TURNS", folder):
                scenes = dict(turns.stages())
            self.assertEqual(len(scenes), 9)
            for name, path in scenes.items():
                with self.subTest(name=name):
                    base = turns.SCENES / f"{name}.usda"
                    stage = path.read_text(encoding="utf-8")
                    sublayer = stage.split("subLayers = [@")[1].split("@")[0]
                    self.assertEqual((path.parent / sublayer).resolve(), base)
                    self.assertIn("0: -15, 24: 15", stage)
                    order = base.read_text(encoding="utf-8").split('def Camera "Camera"')[1]
                    order = order.split("xformOpOrder = [")[1].split("]")[0]
                    self.assertIn(f'["xformOp:rotateY:orbit", {order}]', stage)

    def test_missing_pieces_stop_the_run_before_the_first_render(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            output = root / "results"
            with (
                patch.object(turns, "ROOT", root),
                patch.object(turns, "measure") as measure,
                patch("sys.stderr", new_callable=io.StringIO) as error,
                self.assertRaises(SystemExit) as exit_code,
            ):
                turns.main(["--out", str(output)])
            self.assertEqual(exit_code.exception.code, 2)
            self.assertIn("just fixtures chess-set", error.getvalue())
            measure.assert_not_called()
            self.assertFalse(output.exists())

    def test_speed_times_the_same_live_view_and_rejects_a_stale_picture(self):
        def compare(command, check):
            folder = Path(command[-1])
            folder.mkdir()
            self.assertEqual(command[1], "live")
            self.assertEqual(command[2].name, folder.name[:-2] + "-moves.usda")
            self.assertEqual(command[3:11], [
                "--frame", "0", "--to", "24", "--size", "1920x1080", "--samples", "4",
            ])
            report = {
                "pictures_a_second": 30.9999,
                "size": [1920, 1080],
                "on_the_way": {"samples": 0 if folder.name == stale else 1, "drawn": [960, 540]},
                "problems": [],
                "leaves_out": [],
            }
            (folder / "numbers.json").write_text(json.dumps(report), encoding="utf-8")
            return subprocess.CompletedProcess(command, 1)  # The reference is too noisy.

        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            hardware = {"chip": "a different Mac", "macOS": "26"}
            with (
                patch.object(turns, "ROOT", root),
                patch.object(turns.subprocess, "run", compare),
                patch.object(turns, "machine", return_value=hardware),
                patch.dict(os.environ, CARGO_TARGET_DIR=temporary),
                patch("builtins.print"),
            ):
                for stale, status in [(None, 0), ("glass-2", 1)]:
                    folder = root / str(status)
                    self.assertEqual(turns.main(["--out", str(folder), "--speed"]), status)
                    report = json.loads((folder / "summary.json").read_text(encoding="utf-8"))
                    self.assertEqual(report["machine"], hardware)
                    runs = report["runs"]
                    self.assertEqual(len(runs), 6)
                    self.assertEqual(runs["drink-3"]["pictures_a_second"], 30.9999)
                    self.assertEqual(runs["glass-2"]["samples"], int(stale is None))
                    self.assertNotIn("visible", runs["drink-3"])

    def test_a_failed_sheet_keeps_its_numbers_and_the_next_scene_runs(self):
        def compare(command, check):
            folder = Path(command[-1])
            if folder.name == "missing":
                return subprocess.CompletedProcess(command, 2)
            folder.mkdir()
            report = {
                "pictures_a_second": 33.0,
                "on_the_way": {"samples": 1, "visible": 0.09999},
                "on_the_way_frame": 11.25,
                "problems": [],
                "leaves_out": [],
            }
            (folder / "numbers.json").write_text(json.dumps(report), encoding="utf-8")
            return subprocess.CompletedProcess(command, int(folder.name == "off"))

        with tempfile.TemporaryDirectory() as temporary:
            with patch.object(turns.subprocess, "run", compare), patch("builtins.print"):
                for names, status in [(("off", "next"), 1), (("missing", "off", "next"), 2)]:
                    folder = Path(temporary) / str(status)
                    scenes = [(name, name) for name in names]
                    self.assertEqual(turns.measure("compare", folder, scenes), status)
                    report = json.loads((folder / "summary.json").read_text(encoding="utf-8"))
                    self.assertEqual(list(report), list(names))
                    self.assertEqual(report["off"]["visible"], 0.09999)
                    self.assertEqual(report["next"]["frame"], 11.25)
                    with self.assertRaises(FileExistsError):
                        turns.measure("compare", folder, scenes)
