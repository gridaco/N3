"""The selection must never hide a test in another module, or a failure."""

from subprocess import CompletedProcess
import unittest
from unittest.mock import patch

import checks


class Selection(unittest.TestCase):
    @patch.object(checks, "METAL", {"renderer::": 2})
    @patch.object(checks, "WITHOUT_METAL", {"renderer::cpu"})
    def test_similar_names_and_cpu_cases_in_a_drawing_suite_still_run(self):
        names = ["renderer::draw", "renderer::cpu", "other::renderer::draw", "new_test"]
        with patch.object(checks, "test_names", return_value=names), patch("subprocess.run") as run, patch("builtins.print"):
            checks.cpu()
        command = run.call_args.args[0]
        self.assertEqual(command[command.index("--exact"):], ["--exact", "--skip", "renderer::draw"])
        with self.assertRaisesRegex(ValueError, "found 3"):
            checks.drawing_tests([*names, "renderer::new"])

    def test_a_failed_shader_does_not_stop_the_other_checks(self):
        listing = [["draw::a", "draw::b", "draw::slow"], ["draw::slow"]]
        results = [CompletedProcess([], 101), CompletedProcess([], 0)]
        with patch.object(checks, "test_names", side_effect=listing), patch("subprocess.run", side_effect=results) as run:
            failed = checks.probe(["n3-render", "--lib"], ["draw::"], 2)
        self.assertEqual(failed, ["draw::a"])
        commands = [call.args[0][-2:] for call in run.call_args_list]
        self.assertEqual(commands, [["--exact", "draw::a"], ["--exact", "draw::b"]])

    def test_a_missing_drawing_test_is_an_error(self):
        with patch.object(checks, "test_names", return_value=[]), self.assertRaisesRegex(ValueError, "found 0"):
            checks.probe(["n3-viewer"], ["missing"], 1)
