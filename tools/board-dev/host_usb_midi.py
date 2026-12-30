"""Closed-loop USB MIDI timing test against a board running the usb_midi scenario (run on the host).

usage: host_usb_midi.py <Raspberry|Orange> <straight|swing|cc|looper|notes_in|hold_trig|tempo_mod> <result.json>
straight: Start, 24 PPQN clock at 100 BPM for 120 s, 140 BPM for 60 s, Stop. swing: 100 BPM for 30 s
with the board on Swing 4:5. cc: 100 BPM for 36 s with CC1 at 16, 48 and 96 for 12 s each; the board
maps CC1 to the mirrored Drum's Vel Scale, so its velocity must follow each value from the next step on.
looper: 100 BPM for four passes of an 8-step 1/8 Looper, keyboard notes on channel 1 at Start, early
in step 3 and late in step 5, and one more after Stop. notes_in: 20 keyboard notes, 10 with every
note echoed back after 5 ms, a key released just after the sequenced note-off of the same note, then
10 echoed after 80 ms and Stop. hold_trig: 100 BPM for 6 s while the board's Life layer lights one tile
for a step and goes dark; its one Hold note must last that step (a 1/16 at 100 BPM, 150 ms). tempo_mod: no clock; on the board's own clock, with an LFO and CC1 both
on BPM, four fast CC1 sweeps, the last held at 64, then 6 s of the board's clock out. Every incoming message is stamped with perf_counter while the same loop
sends the clock, so the stamps share the clock's time base. Intervals near a clock pulse the host
itself sent more than 1 ms late are left out of the interval checks and counted. So are stamps taken
after the loop itself went more than 1 ms between two polls (the host stalled, and the messages that came
in meanwhile are stamped late), up to 2 ms after the stall: they leave out the intervals and note lengths
they end. Past 10% of the intervals skipped, when the hold_trig note's own stamps are unreliable or a late
pulse falls under it, or when the host went 50 ms between two polls (not counting a send) in a looper or notes_in run, the run
is VOID: the host was too busy to judge the board, which is neither a pass nor a fail. Needs
python-rtmidi. The stamp stays the poll's perf_counter: python-rtmidi's per-message delta time is the driver's, in whole milliseconds on
WinMM, as coarse as the 2 ms tolerance.
"""
import ctypes
import json
import statistics
import sys
import time

import rtmidi

DRUM, MIDI_DRUM = 0, 9
TOLERANCE_MS = 2.0
HOST_LATE_S = 0.001
# A message the stall held back can still come in a few polls later, after one empty poll.
STALL_SETTLE_S = 0.002
# The coarse cases (notes_in, looper, echo_repeat, two_layers) judge in tens of milliseconds at least.
COARSE_STALL_S = 0.05
VOID_SKIPPED_FRACTION = 0.10
DURATION_TOLERANCE_MS = 3.0
HOLD_TRIG_STEP_MS = 60000 / 100 / 4
CC_STEPS = [(0.0, 16), (12.0, 48), (24.0, 96)]
# One 1/8 step at 100 BPM plus a margin: a CC applies from the next step on.
CC_SETTLE_S = 0.35
STEP_S, LOOP_S = 0.3, 2.4
# (seconds after Start, note, the Looper step it must land on); the last is played 1 s after Stop.
LOOPER_TAPS = [(0.010, 60, 0), (0.650, 61, 2), (1.450, 62, 5), (10.6, 63, 0)]
LOOPER_PLAYED_S = 4 * LOOP_S
HOLD_S = 0.06
NOTES_PLAIN = [(0.5 + 0.3 * i, 62 + i) for i in range(20)]
NOTES_ECHO_5 = [(7.0 + 0.3 * i, 62 + i) for i in range(10)]
NOTES_ECHO_80 = [(15.5 + 0.3 * i, 62 + i) for i in range(10)]
NOTES_PLAYED_S = 19.2
# Key 60 is held from 10.75 s; the sequenced note 60 sounds at 9.6 s and 12.0 s for 150 ms. MIDI In drops
# a note-on of a key Octessera itself played within the last second, so the key waits more than 1 s
# after the 9.6 s note.
HELD_KEY_S, SEQUENCED_OFF_S = 10.75, (12.08, 12.5)
HELD_KEY_RELEASED = []
# tempo_mod: CC1 sweeps 0-127-0 (254 messages in about 1 s) every 3 s on the board's own clock, the last
# one stopping at 64, which CC In maps to BPM 40 + 64/127 * 200.
TEMPO_SWEEP_STEP_S, TEMPO_SWEEPS, TEMPO_HELD_CC = 0.004, 4, 64
TEMPO_HELD_BPM = 40 + TEMPO_HELD_CC / 127 * 200
TEMPO_LISTEN_S = 2.0 + 3.0 * TEMPO_SWEEPS + 6.0


def port(ports, name):
    return next(i for i, label in enumerate(ports) if name in label and "Octessera" in label)


def drive(name, segments, sends=(), react=None, clock=True):
    """Plays Start, the clock segments and Stop, then listens for 3 s. sends holds (seconds after Start,
    message) pairs; react(seconds after Start, message) returns (delay, message) pairs to send back.
    Without clock it only sends and listens for the segments' length, leaving the board on its own clock."""
    ctypes.windll.winmm.timeBeginPeriod(1)
    ctypes.windll.kernel32.SetPriorityClass(ctypes.windll.kernel32.GetCurrentProcess(), 0x80)
    ctypes.windll.kernel32.SetThreadPriority(ctypes.windll.kernel32.GetCurrentThread(), 15)
    midi_in, midi_out = rtmidi.MidiIn(), rtmidi.MidiOut()
    midi_in.ignore_types(sysex=True, timing=False, active_sense=True)
    midi_in.open_port(port(midi_in.get_ports(), name))
    midi_out.open_port(port(midi_out.get_ports(), name))
    received, ticks, changes, late, sent_log, stalled = [], [], [], [], [], []
    previous, backlog, stall_end = time.perf_counter(), False, float("-inf")
    longest_gap = longest_send = 0.0
    slow_sends = 0
    origin = time.perf_counter() + 0.5
    pending = sorted((origin + offset, message) for offset, message in sends)

    def send(message):
        nonlocal previous, backlog, stall_end, longest_send, slow_sends
        began = time.perf_counter()
        midi_out.send_message(message)
        done = time.perf_counter()
        took = done - began
        longest_send = max(longest_send, took)
        previous += took
        if took > HOST_LATE_S:
            backlog, stall_end = True, done
            slow_sends += 1

    def until(deadline):
        nonlocal previous, backlog, stall_end, longest_gap
        while time.perf_counter() < deadline:
            message = midi_in.get_message()
            now = time.perf_counter()
            longest_gap = max(longest_gap, now - previous)
            if now - previous > HOST_LATE_S:
                backlog, stall_end = True, now
            previous = now
            if not message:
                backlog = False
            else:
                received.append((now, message[0]))
                if backlog or now - stall_end <= STALL_SETTLE_S:
                    stalled.append(now)
                if react:
                    pending.extend((now + delay, reply) for delay, reply in react(now - origin, message[0]))
                    pending.sort()
            while pending and pending[0][0] <= now:
                reply = pending.pop(0)[1]
                send(reply)
                sent_log.append((time.perf_counter(), reply))

    until(origin)
    if not clock:
        until(origin + sum(seconds for _, seconds in segments))
        midi_in.close_port()
        midi_out.close_port()
        return {"start": origin, "stop": time.perf_counter(), "ticks": [], "changes": [], "received": received,
                "host_late": [], "host_stalls": stalled, "sent": sent_log, "ccs": [(t, m[2]) for t, m in sent_log if m[0] == 0xB0],
                "longest_poll_gap_s": longest_gap, "longest_send_s": longest_send, "slow_sends": slow_sends}
    send([0xFA])
    sent = time.perf_counter()
    due = sent
    for bpm, seconds in segments:
        changes.append((due, bpm))
        for _ in range(round(seconds * bpm * 24 / 60)):
            until(due)
            send([0xF8])
            ticks.append(time.perf_counter())
            if ticks[-1] - due > HOST_LATE_S:
                late.append(ticks[-1])
            due += 60 / bpm / 24
    until(due)
    send([0xFC])
    stop = time.perf_counter()
    until(stop + 3.0)
    midi_in.close_port()
    midi_out.close_port()
    return {"start": sent, "origin": origin, "stop": stop, "ticks": ticks, "changes": changes, "received": received,
            "host_late": late, "host_stalls": stalled, "sent": sent_log, "ccs": [(t, message[2]) for t, message in sent_log if message[0] == 0xB0],
            "longest_poll_gap_s": longest_gap, "longest_send_s": longest_send, "slow_sends": slow_sends}


def board_blocked(seconds):
    return f"the board took {seconds * 1000:.0f} ms to accept one MIDI message"


def coarse_verdict(problems, *runs, kept=()):
    """A coarse case leaves a short host stall alone, but a host that went COARSE_STALL_S or more between
    two polls, not counting the time inside a send, may have made its misses itself: the run is VOID,
    with its problems kept as unjudged. A send that took COARSE_STALL_S or more is the board not
    accepting MIDI, which fails. The kept problems, counts and notes that never ended, fail either way: a stall delays stamps, it does
    not drop or hold a note."""
    stuck = max(run["longest_send_s"] for run in runs)
    if stuck >= COARSE_STALL_S:
        kept = [*kept, board_blocked(stuck)]
    gap = max(run["longest_poll_gap_s"] for run in runs)
    if gap < COARSE_STALL_S:
        return [*kept, *problems], None
    return list(kept), (f"the host went {gap * 1000:.0f} ms between two polls: too busy to judge the board"
                        + (f" (unjudged: {'; '.join(problems)})" if problems else ""))


def notes(received):
    """(channel, note, on, off, velocity) for every note-on, off None when it never ended."""
    held, found = {}, []
    for t, message in received:
        status = message[0] & 0xF0
        if status not in (0x80, 0x90):
            continue
        key = (message[0] & 0x0F, message[1])
        if status == 0x90 and message[2] > 0:
            entry = [key[0], key[1], t, None, message[2]]
            found.append(entry)
            held.setdefault(key, []).append(entry)
        elif held.get(key):
            held[key].pop(0)[3] = t
    return found


def span(values):
    return {"n": len(values), "min": round(min(values), 2), "max": round(max(values), 2),
            "mean": round(statistics.fmean(values), 2)} if values else {"n": 0}


def analyze_cc(run):
    """Each CC value's window must play one velocity, and the velocities must rise with the values."""
    problems, windows = [], []
    drum = [n for n in notes(run["received"]) if n[0] == DRUM]
    bounds = [t for t, _ in run["ccs"]] + [run["stop"]]
    for (sent, value), end in zip(run["ccs"], bounds[1:]):
        velocities = sorted({n[4] for n in drum if sent + CC_SETTLE_S <= n[2] < end})
        windows.append({"cc": value, "velocities": velocities})
        if len(velocities) != 1:
            problems.append(f"CC1 {value}: Drum velocities {velocities} from one step after it, not one value")
    played = [w["velocities"][0] for w in windows if len(w["velocities"]) == 1]
    if len(played) == len(windows) and played != sorted(set(played)):
        problems.append(f"Drum velocities {played} do not rise with CC1 {[w['cc'] for w in windows]}")
    return problems, {"windows": windows, "ccs_sent": len(run["ccs"])}


def keys(taps, hold=0.15):
    return [(t, [0x90, note, 100]) for t, note in taps] + [(t + hold, [0x80, note, 0]) for t, note in taps]


def echo_notes(offset, message):
    """Echoes every note after 5 ms in its window and after 80 ms from 15.5 s on; releases the held key
    the moment the sequenced note-off of the same note arrives."""
    note = message[0] & 0xE0 == 0x80
    if (note and message[0] & 0xF0 == 0x80 and message[1] == 60 and not HELD_KEY_RELEASED
            and SEQUENCED_OFF_S[0] <= offset <= SEQUENCED_OFF_S[1]):
        HELD_KEY_RELEASED.append(offset)
        return [(0.002, [0x80, 60, 0])]
    if note and 7.0 <= offset < 10.3:
        return [(0.005, message)]
    if note and offset >= 15.5:
        return [(0.080, message)]
    return []


def analyze_looper(run):
    """Each tap sounds once live, lands on its step and replays once a pass, within half a step of its
    press time plus whole loops; the tap after Stop only sounds live. A tap that never sounded and a
    note that never ended are kept: no host stall explains them."""
    problems, metrics = [], {}
    found = [n for n in notes(run["received"]) if n[0] == DRUM]
    hanging = sum(1 for n in found if n[3] is None)
    kept = [f"{hanging} Drum notes never ended"] if hanging else []
    for at, note, step in LOOPER_TAPS:
        pressed = run["start"] + at
        ons = [n[2] - run["start"] for n in found if n[1] == note]
        if not ons:
            kept.append(f"note {note} at {at} s never sounded")
            continue
        live = [t for t in ons if at <= t <= at + 0.1]
        replays = [t for t in ons if t > at + 0.1]
        expected = [at + k * LOOP_S for k in range(1, 5) if at + k * LOOP_S < LOOPER_PLAYED_S]
        if pressed > run["stop"]:
            expected = []
        misses = [e for e in expected if not any(abs(t - e) <= STEP_S / 2 for t in replays)]
        metrics[str(note)] = {"live": [round(t, 3) for t in live], "replays": [round(t, 3) for t in replays],
                              "replay_step_offsets_ms": [round(((t % LOOP_S) - step * STEP_S) * 1000, 1) for t in replays]}
        if len(live) != 1:
            problems.append(f"note {note} at {at} s sounded {len(live)} times live")
        if misses or len(replays) != len(expected):
            problems.append(f"note {note}: replays at {metrics[str(note)]['replays']}, expected one within half a step of each of {expected}")
    return problems, metrics, kept


def analyze_notes_in(run):
    """Keys that never came back, mirrored notes that never ended and an echo that keeps feeding back
    are kept: no host stall explains them."""
    problems, metrics, kept = [], {}, []
    found = [n for n in notes(run["received"]) if n[0] == DRUM]
    hanging = sum(1 for n in found if n[3] is None)
    if hanging:
        kept.append(f"{hanging} mirrored notes never ended")
    # Keys go out at their offsets from the origin the sends are scheduled on, which Start follows by up
    # to a millisecond; the Orange mirrors a key in less than that.
    origin = run["origin"]
    open_keys = [k for k in NOTES_PLAIN if not any(n[1] == k[1] and k[0] <= n[2] - origin <= k[0] + 0.1
                                                   and n[3] is not None and n[3] - origin <= k[0] + 0.15 + 1.0 for n in found)]
    metrics["plain_unreleased"] = len(open_keys)
    delays = sorted((n[2] - t) * 1000 for at, key in NOTES_PLAIN for t, message in run["sent"]
                    if message[0] & 0xF0 == 0x90 and message[1] == key and abs(t - origin - at) < 0.05
                    for n in found if n[1] == key and 0 <= n[2] - t <= 0.1)
    if delays:
        metrics["key_to_note_ms"] = {"n": len(delays), "median": round(statistics.median(delays), 2), "max": round(delays[-1], 2)}
    lost = [k for k in open_keys if not any(n[1] == k[1] and k[0] <= n[2] - origin <= k[0] + 1.0 for n in found)]
    if lost:
        kept.append(f"{len(lost)} of 20 keys had no mirrored note-on within 1 s: {lost[:4]}")
    elif open_keys:
        problems.append(f"{len(open_keys)} of 20 keys had no mirrored note-on and note-off within 1 s: {open_keys[:4]}")
    for label, taps in (("echo_5ms", NOTES_ECHO_5), ("echo_80ms", NOTES_ECHO_80)):
        counts = [sum(1 for n in found if n[1] == note and at <= n[2] - origin < at + 0.3) for at, note in taps]
        metrics[label] = counts
        if max(counts) > 2 or min(counts) < 1:
            problems.append(f"{label}: mirrored note-ons per key {counts}, not 1 or 2")
    after = [t - run["stop"] for t, message in run["received"] if t > run["stop"] + 1.0 and message[0] & 0xE0 == 0x80]
    metrics["notes_from_1s_after_stop"] = len(after)
    if after:
        kept.append(f"{len(after)} notes from 1 s after Stop on: the echo keeps feeding back")
    window = (SEQUENCED_OFF_S[0], SEQUENCED_OFF_S[1] + 0.01)
    released = [t for t, message in run["sent"] if message == [0x80, 60, 0] and window[0] <= t - origin <= window[1]]
    lo, hi = origin + HELD_KEY_S - 0.1, (released[0] if released else 0) + 1.0
    span_60 = [n for n in notes([(t, m) for t, m in run["received"] if lo <= t <= hi and len(m) > 1 and m[1] == 60])
               if n[0] == DRUM]
    open_60 = [round(n[2] - origin, 3) for n in span_60 if n[3] is None]
    metrics["held_key"] = {"released_at": [round(t - origin, 3) for t in released],
                           "note_60_ons": [round(n[2] - origin, 3) for n in span_60], "note_60_open": open_60}
    if len(released) != 1:
        problems.append("the sequenced note-off of the held key's note never came, so the key was not released")
    elif open_60:
        kept.append(f"{len(open_60)} of the held key's note-60 note-ons had no note-off by 1 s after its release: {open_60}")
    return problems, metrics, kept


def tempo_sweeps():
    sends, at = [], 2.0
    for sweep in range(TEMPO_SWEEPS):
        down = range(126, TEMPO_HELD_CC - 1, -1) if sweep == TEMPO_SWEEPS - 1 else range(126, -1, -1)
        for value in [*range(0, 128), *down]:
            sends.append((at, [0xB0, 1, value]))
            at += TEMPO_SWEEP_STEP_S
        at += 2.0
    return sends


def analyze_tempo(run):
    """From one second after the last CC on, the board's clock out (LFO on BPM, 1/4) must swing and
    average the held BPM per pulse."""
    problems = []
    pulses = [t for t, message in run["received"] if message[0] == 0xF8 and t > run["ccs"][-1][0] + 1.0]
    bpms = [60 / 24 / (b - a) for a, b in zip(pulses, pulses[1:]) if b > a]
    beats = [statistics.fmean(bpms[i:i + 24]) for i in range(0, len(bpms) - 23, 24)]
    metrics = {"ccs_sent": len(run["ccs"]), "last_cc": run["ccs"][-1][1], "held_bpm": round(TEMPO_HELD_BPM, 2),
               "pulses_after_hold": len(pulses), "mean_bpm": round(statistics.fmean(bpms), 2) if bpms else None,
               "beat_bpm_span": [round(min(beats), 1), round(max(beats), 1)] if beats else None,
               "pulse_bpm_span": [round(min(bpms), 1), round(max(bpms), 1)] if bpms else None}
    if len(pulses) < 24 * 4:
        problems.append(f"only {len(pulses)} clock pulses came back after the last CC")
    elif abs(metrics["mean_bpm"] - TEMPO_HELD_BPM) > 3:
        problems.append(f"the clock averaged {metrics['mean_bpm']} BPM, not the held {TEMPO_HELD_BPM:.1f}")
    if bpms and max(bpms) - min(bpms) < 20:
        problems.append(f"the clock stayed within {metrics['pulse_bpm_span']} BPM: the LFO did not move it")
    return problems, metrics


def analyze_hold_trig(run):
    """One mirrored Hold note, held for the one step its tile stays lit and ended by its Off when the tile
    goes dark, well before Stop."""
    found = [n for n in notes(run["received"]) if n[0] == DRUM]
    unreliable = set(run["host_stalls"])
    hanging = [n for n in found if n[3] is None or n[3] > run["stop"] - 1.0]
    metrics = {"notes": [[n[1], round(n[2] - run["start"], 3), None if n[3] is None else round(n[3] - run["start"], 3)]
                         for n in found], "stop_s": round(run["stop"] - run["start"], 3)}
    problems = [] if found else ["no Hold note sounded: the case did not set up its tile"]
    if hanging:
        problems.append(f"{len(hanging)} Hold notes still sounded 1 s before Stop, after the grid went dark: {metrics['notes'][:4]}")
    lengths = [(n[3] - n[2]) * 1000 for n in found if n[3] is not None and not {n[2], n[3]} & unreliable
               and not any(n[2] - 0.05 <= t <= n[3] for t in run["host_late"])]
    if len(found) != 1 or any(abs(d - HOLD_TRIG_STEP_MS) > DURATION_TOLERANCE_MS for d in lengths):
        problems.append(f"Hold notes {metrics['notes'][:4]}: not one note of one step ({HOLD_TRIG_STEP_MS} ms)")
    if not problems and len(lengths) < len(found):
        metrics["void"] = ("the Hold note was stamped after a host stall or under a late clock pulse: "
                           "the host was too busy to time it")
    return problems, metrics


def analyze(run, phase):
    """analyze_phase's verdict, failing when a send blocked for COARSE_STALL_S or more: the messages
    stamped behind it are late, and the board, not the host, was not accepting MIDI."""
    problems, metrics = analyze_phase(run, phase)
    stuck = run.get("longest_send_s", 0.0)
    if stuck < COARSE_STALL_S:
        return problems, metrics
    metrics.pop("void", None)
    return [*problems, board_blocked(stuck)], metrics


def analyze_phase(run, phase):
    if phase == "tempo_mod":
        return analyze_tempo(run)
    if phase == "hold_trig":
        return analyze_hold_trig(run)
    if phase == "cc":
        return analyze_cc(run)
    problems, metrics = [], {}
    found = notes(run["received"])
    drum = [n for n in found if n[0] == DRUM]
    onsets = [n[2] for n in drum]
    if len(onsets) < 20:
        return [f"only {len(onsets)} Drum notes came back"], metrics
    unreliable = set(run["host_stalls"])
    clean = [not any(a - 0.05 <= t <= b for t in run["host_late"]) and not {a, b} & unreliable
             for a, b in zip(onsets, onsets[1:])]
    ms = [(b - a) * 1000 if ok else None for a, b, ok in zip(onsets, onsets[1:], clean)]
    metrics["host_late_pulses"] = len(run["host_late"])
    metrics["intervals_skipped_for_host"] = clean.count(False)
    metrics["host_stalled_stamps"] = len(unreliable)
    if clean.count(False) > VOID_SKIPPED_FRACTION * len(clean):
        metrics["void"] = (f"{clean.count(False)} of {len(clean)} intervals skipped for host lateness: "
                           f"the host was too busy to judge the board")
    bar = 60 / 100 * 4
    if "void" in metrics:
        pass
    elif phase == "straight":
        change = run["changes"][1][0]
        steady = [d for (a, b), d in zip(zip(onsets, onsets[1:]), ms) if d and run["start"] + bar <= a and b < change]
        metrics["ioi_100_ms"] = span(steady)
        if not steady or any(abs(d - 300) > TOLERANCE_MS for d in steady):
            problems.append(f"100 BPM inter-onset intervals {span(steady)} are not 300 +- {TOLERANCE_MS} ms")
        first = max(i for i, t in enumerate(run["ticks"]) if t <= onsets[0])
        latency = [(t - run["ticks"][first + 12 * i]) * 1000 for i, t in enumerate(onsets)
                   if t < change and t not in unreliable]
        drift = statistics.median(latency[-10:]) - statistics.median(latency[:10])
        metrics["latency_ms"] = span(latency)
        metrics["drift_ms"] = round(drift, 2)
        if abs(drift) >= TOLERANCE_MS:
            problems.append(f"accumulated drift {drift:.2f} ms over the 100 BPM segment")
        follow = [d for (a, b), d in zip(zip(onsets, onsets[1:]), ms) if d and a >= change + 60 / 140 * 4 and b < run["stop"]]
        metrics["ioi_140_ms"] = span(follow)
        if not follow or any(abs(d - 60000 / 140 / 2) > TOLERANCE_MS for d in follow):
            problems.append(f"140 BPM intervals one bar after the change {span(follow)} are not 214.29 +- {TOLERANCE_MS} ms")
    else:
        pairs = [d for a, d in zip(onsets, ms) if a >= run["start"] + bar]
        long_short = [(pairs[i], pairs[i + 1]) for i in range(len(pairs) - 1)
                      if pairs[i] and pairs[i + 1] and pairs[i] < pairs[i + 1]]
        metrics["swing_on_to_off_ms"] = span([a for a, _ in long_short])
        metrics["swing_off_to_on_ms"] = span([b for _, b in long_short])
        # 4:5 puts the offbeat at 4/9 of the beat, 10.67 pulses: external sync plays it on pulse 11.
        if len(long_short) < 10 or any(abs(a - 275) > TOLERANCE_MS or abs(b - 325) > TOLERANCE_MS for a, b in long_short):
            problems.append(f"swung intervals {metrics['swing_on_to_off_ms']} / {metrics['swing_off_to_on_ms']} "
                            f"are not 275 / 325 ms (offbeat on pulse 11)")
    for channel, expected, label in ((DRUM, 100, "mirrored Drum"), (MIDI_DRUM, 150, "MIDI Drum")):
        lengths = [(n[3] - n[2]) * 1000 for n in found if n[0] == channel and n[3] is not None
                   and not any(n[2] - 0.05 <= t <= n[3] for t in run["host_late"])
                   and not {n[2], n[3]} & unreliable]
        metrics[f"{label.replace(' ', '_').lower()}_length_ms"] = span(lengths)
        if not lengths or any(abs(d - expected) > DURATION_TOLERANCE_MS for d in lengths):
            problems.append(f"{label} note lengths {span(lengths)} are not {expected} ms")
    unpaired = [n for n in found if n[3] is None]
    late_on = [n for n in found if n[2] > run["stop"] + 0.05]
    after = [t for t, _ in run["received"] if t > run["stop"] + 0.3]
    metrics["after_stop"] = {"unpaired": len(unpaired), "late_note_ons": len(late_on), "messages_after_300ms": len(after)}
    if unpaired or late_on or after:
        problems.append(f"after Stop: {len(unpaired)} unpaired note-ons, {len(late_on)} note-ons later than 50 ms, "
                        f"{len(after)} messages in the following 2.7 s")
    metrics["notes"] = {"drum": len(drum), "midi_drum": sum(n[0] == MIDI_DRUM for n in found)}
    return problems, metrics


def main():
    name, phase, result = sys.argv[1:4]
    segments = {"straight": [(100, 120), (140, 60)], "swing": [(100, 30)], "cc": [(100, 36)],
                "looper": [(100, LOOPER_PLAYED_S)], "notes_in": [(100, NOTES_PLAYED_S)],
                "hold_trig": [(100, 6)], "tempo_mod": [(None, TEMPO_LISTEN_S)]}[phase]
    sends = {"cc": [(t, [0xB0, 1, value]) for t, value in CC_STEPS],
             "looper": keys([(t, note) for t, note, _ in LOOPER_TAPS], HOLD_S),
             "notes_in": keys(NOTES_PLAIN + NOTES_ECHO_5 + NOTES_ECHO_80) + [(HELD_KEY_S, [0x90, 60, 100])],
             "tempo_mod": tempo_sweeps()}.get(phase, ())
    run = drive(name, segments, sends, echo_notes if phase == "notes_in" else None, clock=phase != "tempo_mod")
    if phase in ("looper", "notes_in"):
        problems, metrics, kept = {"looper": analyze_looper, "notes_in": analyze_notes_in}[phase](run)
        problems, void = coarse_verdict(problems, run, kept=kept)
    else:
        problems, metrics = analyze(run, phase)
        void = None if problems else metrics.get("void")
    with open(result, "w") as out:
        json.dump({"phase": phase, "problems": problems, "void": void, "metrics": metrics, "run": run}, out)
    print(f"{'FAIL' if problems else 'VOID' if void else 'PASS'} usb_midi {phase}: {json.dumps(metrics)}")
    for problem in problems:
        print(f"  - {problem}")


if __name__ == "__main__":
    main()
