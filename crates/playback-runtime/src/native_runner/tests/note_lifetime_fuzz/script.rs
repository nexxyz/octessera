//! A seed's script from Play to the dark ending, and the test that plays every seed with each
//! layer selected.

use super::super::*;
use super::setup::{fuzz_runner, Rng, KEYS_LAYERS, LIFE, LOOPER, SEQUENCER, WANDERER};
use super::sinks::Sinks;
use super::{Counts, Pace, Run, STEP};
use platform_core::DeviceInput;
use std::collections::{BTreeMap, BTreeSet};

const STEPS: usize = 160;
/// The fewest tiles of the alone phase's row a seed checks on each of layers 2 and 3.
const SETTLED_CHECKS: usize = 5;
/// The fewest settled tiles lit by the frames a seed checks on layers 2 and 3 together.
const FRAME_CHECKS: usize = 3;
/// The seeds whose scripts all play a full chord and a key on a held tile; a later seed may miss
/// one by chance, and its notes are checked all the same.
const COVERED_SEEDS: u64 = 100;

/// Plays `seed`'s script with `selected` as the selected layer, checks that no key is left held,
/// and returns what the sinks heard and how many steps played Life's waiting presses.
fn play(seed: u64, selected: usize, pace: Pace) -> (Sinks, usize) {
    let mut folds = 0;
    let origin = std::time::Instant::now();
    let (runner, setup) = fuzz_runner(seed);
    let mut run = Run {
        runner,
        sinks: Sinks::default(),
        rng: Rng(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1),
        reads: Rng(super::setup::seed_option(seed, 8, u64::MAX) | 1),
        pace,
        wire: None,
        lit: [[false; GRID_WIDTH * GRID_HEIGHT]; KEYS_LAYERS],
        armed: [[None; GRID_WIDTH * GRID_HEIGHT]; KEYS_LAYERS],
        alone: [false; KEYS_LAYERS],
        settled_checks: [0; KEYS_LAYERS],
        row_checks: [0; KEYS_LAYERS],
        released: [None; GRID_WIDTH * GRID_HEIGHT],
        unbacked: BTreeMap::new(),
        unbacked_arp: BTreeMap::new(),
        arp_dropped: Default::default(),
        rows: [0; LAYER_COUNT],
        pitches: Default::default(),
        pulses: 0,
        checks: selected == 0,
        external: super::setup::is_external(seed),
        step: 0,
        fingers: BTreeMap::new(),
        switched: false,
        looper_held: None,
        keyboard: BTreeSet::new(),
        pedals: [false; LAYER_COUNT],
        counts: Default::default(),
        clock: origin,
        pulse: super::setup::pulse_length(seed),
        origin,
        nanos: 0.0,
        seed,
        selected,
        stage: "start".into(),
    };
    run.runner.test_set_display_time(run.clock);
    run.hear("setup", &setup);
    if run.external {
        run.runner.transport.sync_source = SyncSource::External;
    }
    // The stalling run sends Send MIDI copies of every instrument to the wire too.
    if pace == Pace::Stalling {
        super::menu_edits::menu_pick_value(&mut run.runner, "midi.sendInstruments", "all");
        run.wire = Some(super::wire::Wire::new(&mut run.runner, origin));
    }
    run.runner.select_active_layer(selected).unwrap();
    run.input("play", json!({ "type": "button_s", "pressed": true }));
    for step in 0..STEPS {
        run.step = step;
        run.stage = format!("step {step}");
        run.frames(step);
        let before = run.fingerprints();
        run.scheduled(step);
        run.unsettle_changed(&before);
        if run.rng.chance(25) {
            run.check_keys(&format!("{step}*"), true);
            let before = run.fingerprints();
            run.change();
            run.unsettle_changed(&before);
            let messages = run.runner.messages_without_snapshot().unwrap();
            run.hear(&format!("{step}*"), &messages);
        }
        if run.rng.chance(20) {
            run.turn_pages(&format!("{step}~"), step);
        }
        if run.rng.chance(8) {
            let before = run.fingerprints();
            run.transport_or_midi(step);
            run.unsettle_changed(&before);
        }
        if run.rng.chance(35) {
            let before = run.fingerprints();
            run.hands_on_keyboard(&format!("{step}k"));
            run.unsettle_changed(&before);
        }
        if run.stalls_at(step) {
            let before = run.fingerprints();
            run.before_stall(step);
            run.unsettle_changed(&before);
        }
        let waiting = run.runner.transport.transport == RuntimeTransportState::Playing
            && run.runner.layers[LIFE].engine.has_unplayed_presses();
        let mut offset = 0;
        while offset < STEP {
            offset += run.step_pulses(&format!("{step}+{offset}"), STEP - offset);
        }
        if waiting && !run.runner.layers[LIFE].engine.has_unplayed_presses() {
            folds += 1;
        }
        run.check_settled(step);
    }
    // Layers 2 and 3 play alone on the schedule, so every seed checks some of their tiles, both
    // those the frames light and the alone phase's dark row; a stall unsettles every tile.
    if run.checks && pace != Pace::Stalling {
        let (frames, rows) = (run.settled_checks, run.row_checks);
        assert!(
            frames[1] + frames[2] >= FRAME_CHECKS
                && rows[1] >= SETTLED_CHECKS
                && rows[2] >= SETTLED_CHECKS,
            "seed {seed}: settled tiles checked per Keys layer: {frames:?} lit by the frames, \
             {rows:?} in the alone phase's row"
        );
    }
    // The stalling run's long reads come while playing and strike One-Shot MIDI Inst. notes,
    // its tiles still settle between them, and a Stop on it owes the wire All Notes Off.
    if pace == Pace::Stalling {
        let (reads, one_shots) = (run.counts.stall_reads, run.counts.stall_one_shots);
        let wired_stops = run.counts.wired_stops;
        let settled = run
            .settled_checks
            .iter()
            .chain(&run.row_checks)
            .sum::<usize>();
        assert!(
            reads > 0 && one_shots > 0 && settled > 0 && wired_stops > 0,
            "seed {seed}: {reads} long reads while playing, {one_shots} One-Shot MIDI Inst. notes \
             in them, {settled} settled tiles checked, {wired_stops} Stops owing All Notes Off"
        );
    }
    // On an external clock the last beat of a stall's backlog still sounds, late.
    let (stalls, late) = (run.counts.external_stalls, run.counts.last_beat_strikes);
    assert!(
        stalls == 0 || late > 0,
        "seed {seed}: {stalls} external stalls strike nothing in their last beat before its last pulse"
    );
    // Every run stops, pauses with an edit at rest, restarts and resyncs, the Looper included,
    // and checks what each lets go of. The Looper lands with a replayed key held but on the
    // stalling run, where another layer's key on the Sampler may share the replay's pitch and pad
    // and end it first.
    let Counts {
        stops,
        lane_stops,
        midi_lane_stops,
        pauses,
        paused_edits,
        starts,
        continues,
        resyncs,
        looper_restarts,
        looper_resyncs,
        ..
    } = run.counts;
    assert!(
        stops > 0
            && lane_stops > 0
            && midi_lane_stops > 0
            && pauses > 0
            && paused_edits > 0
            && starts > 0
            && continues > 0
            && resyncs > 0
            && looper_restarts > 0
            && (looper_resyncs > 0 || pace == Pace::Stalling),
        "seed {seed}: {stops} Stops, {lane_stops} of them on a lane bend, {midi_lane_stops} on a MIDI Inst. lane bend, {pauses} Pauses with \
         {paused_edits} edits at rest, {starts} MIDI Starts, {continues} Continues and \
         {resyncs} resyncs checked, {looper_restarts} of them restarting the Looper, \
         {looper_resyncs} landing with a replayed key held"
    );
    run.stage = "arp tiles".into();
    run.step = STEPS;
    let turns = run.counts.arp_turns;
    run.arp_tiles_let_go_a_step_later(STEPS);
    run.arp_lanes_hold_one_turn(STEPS);
    run.arp_key_outlives_its_pad();
    if run.checks {
        let Counts {
            chords,
            sustained,
            shared_tiles,
            other_loads,
            arp_turns,
            ..
        } = run.counts;
        let midi_drums = run.sinks.starts.get("MidiDrum").copied().unwrap_or(0);
        assert!(
            (chords > 0 && shared_tiles > 0 || seed > COVERED_SEEDS)
                && sustained > 0
                && other_loads > 0
                && arp_turns > turns
                && midi_drums > 0,
            "seed {seed}: {chords} full chords, {sustained} tiles kept by a pedal, \
             {shared_tiles} keys on a held tile, {other_loads} loads of another patch, {} Arp \
             turns in the Arp phase, {midi_drums} MIDI Drum starts",
            arp_turns - turns
        );
    }
    run.stage = "silent press".into();
    run.silent_press_beside_a_held_tile(STEPS);
    run.stage = "finish".into();
    finish(&mut run);
    run.check_keys("dark", true);
    assert_dark(&run);
    // A silent tail: with every tile dark and nothing left waiting, nothing sounds.
    let lines = run.sinks.lines.len();
    for offset in 0..8 * STEP {
        run.pulse(&format!("tail+{offset}"));
    }
    assert!(
        run.sinks.lines.len() == lines,
        "the dark tail sounds {:?}",
        &run.sinks.lines[lines..]
    );
    assert_dark(&run);
    if let Some(wire) = &mut run.wire {
        wire.assert_gates_held(seed);
    }
    (std::mem::take(&mut run.sinks), folds)
}

/// Every key is released, and no Arp pool, live key or Delay queue keeps anything.
fn assert_dark(run: &Run) {
    let held =
        (0..LAYER_COUNT * super::TILES).map(|index| (index / super::TILES, index % super::TILES));
    let held = held.filter(|(layer, tile)| run.runner.tile_holders.holds(*layer, *tile));
    let held = held.collect::<Vec<_>>();
    assert!(held.is_empty(), "layers and tiles still held: {held:?}");
    assert_eq!(run.pedals, [false; LAYER_COUNT]);
    let mut left = Vec::new();
    for slot in 0..INSTRUMENT_COUNT as u8 {
        for (pitch, _, holds, ..) in run.runner.held_keys.keys_of(slot) {
            if holds {
                left.push((slot, pitch));
            }
        }
    }
    assert!(
        left.is_empty(),
        "keys still held, as (slot, pitch): {left:?}"
    );
    let pooled = (0..LAYER_COUNT)
        .map(|layer| arp_pool_keys(&run.runner, layer))
        .collect::<Vec<_>>();
    assert!(
        pooled.iter().all(Vec::is_empty),
        "keys still in the Arp pools, as (slot, pitch) per layer: {pooled:?}"
    );
    let live = run.runner.live_key_releases().collect::<Vec<_>>();
    assert!(live.is_empty(), "live keys still down: {live:?}");
    let queued = run
        .runner
        .delayed_link_events
        .iter()
        .map(Vec::len)
        .collect::<Vec<_>>();
    assert!(
        queued.iter().all(|count| *count == 0),
        "Delay queue entries still waiting per layer: {queued:?}"
    );
}

/// Every tile goes dark: the Looper's finger lets go, the Off rows and Always Note Off go back to
/// ending every key, the Keys layers let go, the keyboard lets up, the Looper clears its loop, Life's cells are pressed out, the
/// Sequencer, playing every tile again for a lap, has its pages cleared as they come round, the
/// wanderer's layer turns dark Keys, which drains it, and the queues run out.
fn finish(run: &mut Run) {
    run.let_go_of_looper("dark");
    run.restore_offs("dark");
    let key = format!("layers.{SEQUENCER}.link.triggerProbabilityMode");
    super::menu_edits::menu_pick_value(&mut run.runner, &key, "full");
    let lap = GRID_WIDTH as u32 * run.runner.step_pulses_for_layer(SEQUENCER);
    for offset in 0..lap {
        run.pulse(&format!("lap+{offset}"));
    }
    for layer in 0..KEYS_LAYERS {
        for index in 0..GRID_WIDTH * GRID_HEIGHT {
            if run.lit[layer][index] {
                run.set_tile("dark", layer, index, false, STEPS);
            }
        }
    }
    run.lift_fingers("dark");
    run.lift_keyboard("dark");
    if run.runner.transport.transport != RuntimeTransportState::Playing {
        run.input("dark", json!({ "type": "button_s", "pressed": true }));
    }
    let clear = platform_core::BehaviorActionInput {
        action_type: "clearLoop".into(),
    };
    run.press("dark", LOOPER, DeviceInput::BehaviorAction(clear));
    let cells = run.runner.layers[LIFE].engine.model().unwrap().tiles;
    for index in (0..cells.len()).filter(|index| cells[*index]) {
        let (x, y) = (index % GRID_WIDTH, index / GRID_WIDTH);
        run.press("dark", LIFE, DeviceInput::GridPress { x, y });
        run.press("dark", LIFE, DeviceInput::GridRelease { x, y });
    }
    run.let_pages_turn();
    // Each Sequencer page goes dark as it comes into view, until both pages have shown dark: a
    // page turns every 8 of the layer's Build steps, which a scan's Scan Unit does not set.
    let mut dark_pulses = 0;
    for round in 0..80 {
        let tiles = run.runner.layers[SEQUENCER].engine.model().unwrap().tiles;
        if tiles.contains(&true) {
            dark_pulses = 0;
        }
        for index in (0..tiles.len()).filter(|index| tiles[*index]) {
            let (x, y) = (index % GRID_WIDTH, index / GRID_WIDTH);
            run.press("dark", SEQUENCER, DeviceInput::GridPress { x, y });
            run.press("dark", SEQUENCER, DeviceInput::GridRelease { x, y });
        }
        for offset in 0..STEP {
            run.pulse(&format!("page{round}+{offset}"));
        }
        dark_pulses += STEP;
        let step = run.runner.step_pulses_for_layer(SEQUENCER);
        let build_step = run.runner.layer_step_rate_pulses(SEQUENCER);
        if dark_pulses > 2 * 8 * step.max(build_step) {
            break;
        }
    }
    // The wanderer never goes dark by itself: its layer becomes a dark Keys layer once the
    // others have drained.
    run.runner.catch_up_menu();
    run.runner.select_layer_behavior(WANDERER, "keys").unwrap();
    for offset in 0..16 * STEP {
        run.pulse(&format!("drain+{offset}"));
    }
}

/// Each voice's starts and ends in order, each with when it sounds, in nanoseconds.
type Voices = BTreeMap<String, Vec<(String, u64)>>;

/// What the sinks heard of each voice, by the call of the script that played it, and the calls
/// in the order they first sounded: a clock read's place within its step goes, so reads of
/// several pulses and the pulses they stand for compare alike.
type Heard = (BTreeMap<String, Voices>, Vec<String>);

fn by_call(lines: &[String]) -> Heard {
    let (mut calls, mut order) = (BTreeMap::new(), Vec::new());
    for line in lines {
        let (at, words) = line.split_once(": ").unwrap_or((line, ""));
        let call = at.split('+').next().unwrap_or(at).to_string();
        let mut when = 0;
        let mut heard = Vec::new();
        for word in words.split(' ') {
            match word.strip_prefix('@') {
                Some(nanos) => when = nanos.parse().unwrap(),
                None => heard.push((word, when)),
            }
        }
        if heard.is_empty() {
            continue;
        }
        let voices: &mut Voices = calls.entry(call.clone()).or_insert_with(|| {
            order.push(call);
            BTreeMap::new()
        });
        for (word, when) in heard {
            let name = word.trim_start_matches(['+', '-']);
            let parts = if name.starts_with('t') { 3 } else { 2 };
            let voice = name.split('.').take(parts).collect::<Vec<_>>().join(".");
            voices
                .entry(voice)
                .or_default()
                .push((word.to_string(), when));
        }
    }
    (calls, order)
}

/// Whether `voice` sounds alike in two runs: the same starts and ends in order, each within the
/// 2 ns a pulse's place is rounded by.
fn sounds_alike(voice: &str, voices: &Voices, other: &Voices) -> bool {
    let words = voices.get(voice).map_or(&[][..], Vec::as_slice);
    let others = other.get(voice).map_or(&[][..], Vec::as_slice);
    words.len() == others.len()
        && (words.iter().zip(others))
            .all(|((word, when), (other, at))| word == other && when.abs_diff(*at) <= 2)
}

/// Seeds 1-19, one per wanderer, or those `OCTESSERA_FUZZ_SEEDS` names: one seed, or a range
/// such as `1-200`.
fn seeds() -> std::ops::RangeInclusive<u64> {
    let Ok(seeds) = std::env::var("OCTESSERA_FUZZ_SEEDS") else {
        return 1..=19;
    };
    let number = |text: &str| text.trim().parse::<u64>().expect("OCTESSERA_FUZZ_SEEDS");
    match seeds.split_once('-') {
        Some((first, last)) => number(first)..=number(last),
        None => number(&seeds)..=number(&seeds),
    }
}

/// Each seed plays with layer 1 selected, which checks, while the other selections play alongside
/// on their own threads.
#[test]
fn every_note_ends_once_its_tiles_go_dark_whichever_layer_is_selected() {
    for seed in seeds() {
        std::thread::scope(|scope| {
            let others = (1..LAYER_COUNT)
                .map(|selected| scope.spawn(move || play(seed, selected, Pace::Batched).0))
                .collect::<Vec<_>>();
            let alone = scope.spawn(move || play(seed, 0, Pace::OneByOne).0);
            let stalling = scope.spawn(move || play(seed, 0, Pace::Stalling).0);
            let (first, folds) = play(seed, 0, Pace::Batched);
            assert!(
                folds > 0,
                "seed {seed}: Life's presses never waited for a step"
            );
            first.assert_all_ended(seed);
            let alone = alone
                .join()
                .unwrap_or_else(|panic| std::panic::resume_unwind(panic));
            alone.assert_all_ended(seed);
            stalling
                .join()
                .unwrap_or_else(|panic| std::panic::resume_unwind(panic))
                .assert_all_ended(seed);
            let (batched, one_by_one) = (by_call(&first.lines), by_call(&alone.lines));
            let ((batched, order), (one_by_one, _)) = (batched, one_by_one);
            let none = BTreeMap::new();
            let around = order.iter().chain(one_by_one.keys()).find_map(|at| {
                let voices = batched.get(at).unwrap_or(&none);
                let other = one_by_one.get(at).unwrap_or(&none);
                let voice = voices
                    .keys()
                    .chain(other.keys())
                    .find(|voice| !sounds_alike(voice, voices, other))?;
                Some((at, voice, voices.get(voice), other.get(voice)))
            });
            assert!(
                around.is_none(),
                "seed {seed}: reads of several pulses play otherwise from one pulse at a time: \
                 {around:?}",
            );
            for kind in ["Synth", "Sampler", "Drum", "Midi", "Fm"] {
                let count = first.starts.get(kind).copied().unwrap_or(0);
                assert!(
                    count > 0,
                    "seed {seed}: no {kind} start: {:?}",
                    first.starts
                );
            }
            assert!(first.cuts > 0, "seed {seed}: no end cut a One-Shot");
            let (copies, midi) = first.bends.bent;
            assert!(
                copies > 0 && midi > 0,
                "seed {seed}: {copies} bent Send MIDI copies and {midi} bent MIDI channels heard"
            );
            for (selected, other) in (1..).zip(others) {
                let other = other
                    .join()
                    .unwrap_or_else(|panic| std::panic::resume_unwind(panic));
                let difference = first
                    .lines
                    .iter()
                    .zip(&other.lines)
                    .position(|(a, b)| a != b);
                assert!(
                    first.lines == other.lines,
                    "seed {seed}: layer {selected} selected plays otherwise from {:?}: {:?} vs \
                     {:?}",
                    difference,
                    difference.map(|line| &first.lines[line]),
                    difference.map(|line| &other.lines[line]),
                );
            }
        });
    }
}
