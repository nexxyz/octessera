"""Tests for board_scenarios_usb_checks.py's board-side comparisons on top of a void host run.

usage: python -m unittest tools/board-dev/test_board_scenarios_usb_checks.py
"""
import json
import sys
import tempfile
import unittest
from pathlib import Path
from unittest import mock

sys.path.insert(0, str(Path(__file__).parent))
import board_scenarios_usb_checks as checks  # noqa: E402

VOID = "the host went 200 ms between two polls: too busy to judge the board"


def write(out, name, value):
    (out / name).write_text(json.dumps(value))


def host_result(void=None, pattern=None):
    return {"problems": [], "void": void, "metrics": {"pattern": pattern} if pattern else {}}


def looper_patch(steps):
    return {"runtimeConfig": {"layers": [{"build": {"savedState": {"steps": steps}}}]}}


class VoidRuns(unittest.TestCase):
    def setUp(self):
        self.out = Path(tempfile.mkdtemp())
        patcher = mock.patch.object(checks, "window_counts", return_value=(0, 0, 0, []))
        patcher.start()
        self.addCleanup(patcher.stop)

    def assert_only_void(self, problems):
        self.assertTrue(problems)
        self.assertTrue(all(problem.startswith("VOID: ") or ": VOID: " in problem for problem in problems), problems)

    def test_two_layers_does_not_compare_a_void_runs_pass_pattern(self):
        write(self.out, "usb-midi-two_layers_l1.json", host_result(pattern=[[0, "on"], [3, "off"]]))
        write(self.out, "usb-midi-two_layers_l2.json", host_result(VOID, pattern=[[0, "on"]]))
        problems, _ = checks.usb_two_layers("rpi", self.out)
        self.assert_only_void(problems)

    def test_two_layers_still_compares_two_judged_runs(self):
        write(self.out, "usb-midi-two_layers_l1.json", host_result(pattern=[[0, "on"], [3, "off"]]))
        write(self.out, "usb-midi-two_layers_l2.json", host_result(pattern=[[0, "on"]]))
        problems, _ = checks.usb_two_layers("rpi", self.out)
        self.assertTrue([p for p in problems if "selected" in p])

    def test_looper_does_not_judge_the_saved_steps_of_a_void_run(self):
        write(self.out, "usb-midi-looper.json", host_result(VOID))
        write(self.out, "looper-patch.json", looper_patch([[{"tile": 0, "kind": "press"}]]))
        problems, _ = checks.usb_looper("rpi", self.out)
        self.assert_only_void(problems)

    def test_looper_still_judges_the_saved_steps_of_a_judged_run(self):
        write(self.out, "usb-midi-looper.json", host_result())
        write(self.out, "looper-patch.json", looper_patch([[{"tile": 0, "kind": "press"}]]))
        problems, _ = checks.usb_looper("rpi", self.out)
        self.assertTrue([p for p in problems if p.startswith("tile ")])


if __name__ == "__main__":
    unittest.main()
