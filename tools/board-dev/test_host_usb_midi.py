"""Tests for host_usb_midi.py's host-lateness handling with synthetic runs; no MIDI port is opened.

usage: python -m unittest tools/board-dev/test_host_usb_midi.py
"""
import ctypes
import sys
import types
import unittest
from pathlib import Path
from unittest import mock

sys.path.insert(0, str(Path(__file__).parent))
try:
    import rtmidi  # noqa: F401
except ImportError:
    sys.modules["rtmidi"] = types.ModuleType("rtmidi")
import host_usb_midi as host  # noqa: E402


def swing_run(stalled_onsets):
    """40 Drum notes alternating 275 / 325 ms apart from one bar after Start, each 100 ms long. A stalled
    note's stamps come 20 ms late, which would fail the swing check if they were trusted."""
    onsets, t = [], 2.4
    for i in range(40):
        onsets.append(t)
        t += 0.275 if i % 2 == 0 else 0.325
    received, stalls = [], []
    for i, on in enumerate(onsets):
        late = 0.02 if i in stalled_onsets else 0.0
        received += [(on + late, [0x90, 36, 100]), (on + 0.1, [0x80, 36, 0])]
        if late:
            stalls.append(on + late)
    return {"start": 0.0, "stop": onsets[-1] + 1.0, "ticks": [], "changes": [], "received": received,
            "host_late": [], "host_stalls": stalls}


def hold_run(on, stalls=()):
    return {"start": 0.0, "stop": 6.0, "received": [(on, [0x90, 36, 100]), (on + 0.15, [0x80, 36, 0])],
            "host_late": [], "host_stalls": list(stalls)}


class IntervalSkipping(unittest.TestCase):
    def test_a_clean_run_skips_nothing(self):
        problems, metrics = host.analyze(swing_run(set()), "swing")
        self.assertEqual(metrics["intervals_skipped_for_host"], 0)
        self.assertNotIn("void", metrics)
        self.assertFalse([p for p in problems if "swung" in p])

    def test_a_stalled_stamp_skips_its_two_intervals_and_is_not_blamed_on_the_board(self):
        problems, metrics = host.analyze(swing_run({10}), "swing")
        self.assertEqual(metrics["intervals_skipped_for_host"], 2)
        self.assertNotIn("void", metrics)
        self.assertFalse([p for p in problems if "swung" in p])

    def test_a_stamp_the_host_stalled_would_fail_the_board_unskipped(self):
        run = swing_run({10})
        run["host_stalls"] = []
        problems, _ = host.analyze(run, "swing")
        self.assertTrue([p for p in problems if "swung" in p])

    def test_too_many_skipped_intervals_void_the_run(self):
        problems, metrics = host.analyze(swing_run({5, 10, 15, 20, 25, 30}), "swing")
        self.assertFalse([p for p in problems if "swung" in p])
        self.assertIn("12 of 39 intervals skipped", metrics["void"])


class HoldTrig(unittest.TestCase):
    def test_a_clean_hold_note_is_judged(self):
        problems, metrics = host.analyze(hold_run(1.0), "hold_trig")
        self.assertEqual(problems, [])
        self.assertNotIn("void", metrics)

    def test_a_hold_note_stamped_after_a_stall_voids_the_run(self):
        problems, metrics = host.analyze(hold_run(1.02, stalls=[1.02]), "hold_trig")
        self.assertEqual(problems, [])
        self.assertIn("too busy", metrics["void"])

    def test_a_hanging_note_still_fails_when_the_host_stalled(self):
        run = hold_run(1.02, stalls=[1.02])
        run["received"] = [(1.02, [0x90, 36, 100])]
        problems, metrics = host.analyze(run, "hold_trig")
        self.assertTrue([p for p in problems if "still sounded" in p])
        self.assertNotIn("void", metrics)

    def test_a_hold_note_under_a_late_clock_pulse_voids_the_run(self):
        run = hold_run(1.0)
        run["received"][1] = (1.17, [0x80, 36, 0])
        run["host_late"] = [1.1]
        problems, metrics = host.analyze(run, "hold_trig")
        self.assertEqual(problems, [])
        self.assertIn("too busy", metrics["void"])

    def test_a_hold_note_of_the_wrong_length_still_fails_when_the_host_kept_up(self):
        run = hold_run(1.0)
        run["received"][1] = (1.3, [0x80, 36, 0])
        problems, metrics = host.analyze(run, "hold_trig")
        self.assertTrue(problems)
        self.assertNotIn("void", metrics)


class FakeClock:
    t = 0.0

    def __call__(self):
        self.t += 0.0001
        return self.t


class FakeIn:
    """Stalls the host for 10 ms inside poll 100, which returns a message, then has one more waiting, then
    an empty poll, and one message long after."""

    def __init__(self, clock):
        self.clock, self.calls = clock, 0

    def ignore_types(self, **_):
        pass

    def get_ports(self):
        return ["Octessera test"]

    def open_port(self, _):
        pass

    def close_port(self):
        pass

    def get_message(self):
        self.calls += 1
        if self.calls == 100:
            self.clock.t += 0.01
        return {100: ([0x90, 36, 100], 0.0), 101: ([0x80, 36, 0], 0.0), 200: ([0x90, 37, 100], 0.0)}.get(self.calls)


class FakeOut(FakeIn):
    def send_message(self, _):
        pass


class FakeLateIn(FakeIn):
    """As FakeIn, but the second stalled message only arrives after an empty poll."""

    def get_message(self):
        self.calls += 1
        if self.calls == 100:
            self.clock.t += 0.01
        return {100: ([0x90, 36, 100], 0.0), 102: ([0x80, 36, 0], 0.0), 200: ([0x90, 37, 100], 0.0)}.get(self.calls)


class FakeQuietIn(FakeIn):
    """Never stalls on its own: two messages are waiting once the clock is past 0.75 s, after the send."""

    def __init__(self, clock):
        super().__init__(clock)
        self.waiting = [([0x90, 36, 100], 0.0), ([0x80, 36, 0], 0.0)]

    def get_message(self):
        return self.waiting.pop(0) if self.clock.t > 0.75 and self.waiting else None


class FakeBlockedOut(FakeOut):
    def send_message(self, _):
        self.clock.t += 0.3


def drive_with(midi_in, midi_out=FakeOut, seconds=0.05, **kwargs):
    clock = FakeClock()
    fake = mock.Mock(MidiIn=lambda: midi_in(clock), MidiOut=lambda: midi_out(clock))
    with mock.patch.object(host, "rtmidi", fake), mock.patch.object(host.time, "perf_counter", clock), \
            mock.patch.object(ctypes, "windll", create=True):
        return host.drive("Octessera", [(None, seconds)], clock=False, **kwargs)


class StallDetection(unittest.TestCase):
    def test_stamps_taken_after_a_stall_inside_a_poll_while_the_stalled_queue_drains_are_unreliable(self):
        run = drive_with(FakeIn)
        stamps = [t for t, _ in run["received"]]
        self.assertEqual(len(stamps), 3)
        self.assertEqual(run["host_stalls"], stamps[:2])

    def test_a_message_the_stall_held_back_past_an_empty_poll_is_unreliable_too(self):
        run = drive_with(FakeLateIn)
        stamps = [t for t, _ in run["received"]]
        self.assertEqual(len(stamps), 3)
        self.assertEqual(run["host_stalls"], stamps[:2])


class CoarseCases(unittest.TestCase):
    def test_drive_records_the_longest_gap_between_two_polls(self):
        gap = drive_with(FakeIn)["longest_poll_gap_s"]
        self.assertTrue(0.01 < gap < 0.011, gap)

    def test_time_inside_a_send_is_not_a_host_stall_but_a_board_not_accepting_midi(self):
        run = drive_with(FakeIn, FakeBlockedOut, sends=[(0.01, [0xB0, 1, 2])])
        self.assertLess(run["longest_poll_gap_s"], 0.05)
        self.assertTrue(0.3 <= run["longest_send_s"] < 0.31, run["longest_send_s"])
        problems, void = host.coarse_verdict([], run)
        self.assertEqual(problems, ["the board took 300 ms to accept one MIDI message"])
        self.assertIsNone(void)

    def test_drive_counts_the_sends_over_1_ms(self):
        run = drive_with(FakeIn, FakeBlockedOut, seconds=1.0, sends=[(0.01, [0xB0, 1, 2]), (0.02, [0xB0, 1, 3])])
        self.assertEqual(run["slow_sends"], 2)
        self.assertEqual(drive_with(FakeIn, sends=[(0.01, [0xB0, 1, 2])])["slow_sends"], 0)

    def test_stamps_queued_behind_a_blocked_send_are_unreliable_and_fail_the_fine_timing_case(self):
        run = drive_with(FakeQuietIn, FakeBlockedOut, seconds=1.0, sends=[(0.001, [0xB0, 1, 2])])
        self.assertEqual(len(run["host_stalls"]), 2)
        problems, metrics = host.analyze(run, "swing")
        self.assertIn("the board took 300 ms to accept one MIDI message", problems)
        self.assertNotIn("void", metrics)

    def test_a_coarse_case_is_judged_when_the_host_kept_polling(self):
        self.assertEqual(host.coarse_verdict(["a miss"], {"longest_poll_gap_s": 0.01, "longest_send_s": 0.0}), (["a miss"], None))

    def test_a_long_host_stall_voids_a_coarse_case_and_keeps_its_misses_unjudged(self):
        problems, void = host.coarse_verdict(["a miss"], {"longest_poll_gap_s": 0.01, "longest_send_s": 0.0}, {"longest_poll_gap_s": 0.2, "longest_send_s": 0.0})
        self.assertEqual(problems, [])
        self.assertIn("200 ms", void)
        self.assertIn("a miss", void)

    def test_count_and_hanging_problems_still_fail_through_a_long_host_stall(self):
        problems, void = host.coarse_verdict(["a late note"], {"longest_poll_gap_s": 0.2, "longest_send_s": 0.0},
                                             kept=["0 of 10 quick key 60 presses forwarded"])
        self.assertEqual(problems, ["0 of 10 quick key 60 presses forwarded"])
        self.assertIn("a late note", void)

    def test_a_looper_tap_that_never_sounded_is_kept_as_a_count_problem(self):
        received = []
        for at, note, step in host.LOOPER_TAPS[1:3]:
            received += [(at, [0x90, note, 100]), (at + 0.1, [0x80, note, 0])]
        run = {"start": 0.0, "stop": host.LOOPER_PLAYED_S, "received": received}
        problems, _, kept = host.analyze_looper(run)
        self.assertEqual(kept, ["note 60 at 0.01 s never sounded", "note 63 at 10.6 s never sounded"])
        self.assertFalse(any(problem.startswith(("note 60", "note 63")) for problem in problems))

    def test_a_looper_note_that_never_ended_is_kept_as_hanging(self):
        run = {"start": 0.0, "stop": host.LOOPER_PLAYED_S, "received": [(0.01, [0x90, 60, 100])]}
        _, _, kept = host.analyze_looper(run)
        self.assertIn("1 Drum notes never ended", kept)


if __name__ == "__main__":
    unittest.main()
