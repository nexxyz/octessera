//! A seed's script from Play to the dark ending, and the test that plays every seed with each
//! layer selected.

use super::super::*;
use super::setup::{fuzz_runner, Rng, KEYS_LAYERS, LIFE, LOOPER, SEQUENCER, WANDERER};
use super::sinks::Sinks;
use super::{Run, STEP};
use platform_core::DeviceInput;
use std::collections::BTreeMap;

const STEPS: usize = 160;
/// The fewest tiles of the alone phase's row a seed checks on each of layers 2 and 3.
const SETTLED_CHECKS: usize = 5;
/// The fewest settled tiles lit by the frames a seed checks on layers 2 and 3 together.
const FRAME_CHECKS: usize = 3;

/// Plays `seed`'s script with `selected` as the selected layer, checks that no key is left held,
/// and returns what the sinks heard and how many steps played Life's waiting presses.
fn play(seed: u64, selected: usize) -> (Sinks, usize) {
    let mut folds = 0;
    let mut run = Run {
        runner: fuzz_runner(seed),
        sinks: Sinks::default(),
        rng: Rng(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1),
        lit: [[false; GRID_WIDTH * GRID_HEIGHT]; KEYS_LAYERS],
        armed: [[None; GRID_WIDTH * GRID_HEIGHT]; KEYS_LAYERS],
        alone: [false; KEYS_LAYERS],
        settled_checks: [0; KEYS_LAYERS],
        row_checks: [0; KEYS_LAYERS],
        released: [None; GRID_WIDTH * GRID_HEIGHT],
        unbacked: BTreeMap::new(),
        excused: 0,
        rows: [0; LAYER_COUNT],
        pitches: Default::default(),
        pulses: 0,
        checks: selected == 0,
        external: seed % 4 == 1,
        clock: std::time::Instant::now(),
        seed,
        selected,
        stage: "start".into(),
    };
    run.runner.test_set_display_time(run.clock);
    if run.external {
        run.runner.transport.sync_source = SyncSource::External;
        run.runner.midi.clock_in_enabled = true;
    }
    run.runner.select_active_layer(selected).unwrap();
    run.input("play", json!({ "type": "button_s", "pressed": true }));
    for step in 0..STEPS {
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
        if run.rng.chance(8) {
            let before = run.fingerprints();
            run.transport_or_midi(step);
            run.unsettle_changed(&before);
        }
        let waiting = run.runner.transport.transport == RuntimeTransportState::Playing
            && run.runner.layers[LIFE].engine.has_unplayed_presses();
        for offset in 0..STEP {
            run.pulse(&format!("{step}+{offset}"));
        }
        if waiting && !run.runner.layers[LIFE].engine.has_unplayed_presses() {
            folds += 1;
        }
        run.check_settled(step);
    }
    // Layers 2 and 3 play alone on the schedule, so every seed checks some of their tiles, both
    // those the frames light and the alone phase's dark row.
    if run.checks {
        let (frames, rows) = (run.settled_checks, run.row_checks);
        assert!(
            frames[1] + frames[2] >= FRAME_CHECKS
                && rows[1] >= SETTLED_CHECKS
                && rows[2] >= SETTLED_CHECKS,
            "seed {seed}: settled tiles checked per Keys layer: {frames:?} lit by the frames, \
             {rows:?} in the alone phase's row"
        );
    }
    run.stage = "finish".into();
    finish(&mut run);
    // Every key is released but those held by design, its Off played before its On, which Panic
    // ends.
    run.check_keys("dark", true);
    let held = |run: &Run, all: bool| {
        (0..INSTRUMENT_COUNT as u8)
            .map(|slot| {
                let excused = !all && run.excused & (1 << slot) != 0;
                if excused {
                    Vec::new()
                } else {
                    run.runner.held_keys.held(slot)
                }
            })
            .collect::<Vec<_>>()
    };
    let left = held(&run, false);
    assert!(
        left.iter().all(Vec::is_empty),
        "keys still held, by slot: {left:?}"
    );
    run.runner
        .execute_platform_action(crate::native_menu::PlatformAction::MidiPanic)
        .unwrap();
    let messages = run.runner.messages_without_snapshot().unwrap();
    run.hear("panic", &messages);
    let prefixes = (0..INSTRUMENT_COUNT)
        .filter(|slot| run.excused & (1 << slot) != 0)
        .flat_map(|slot| {
            let midi = run.runner.instruments[slot].midi_output_channel();
            [
                Some(format!("a{slot}.")),
                Some(format!("t{slot}.")),
                midi.map(|channel| format!("m{channel}.")),
            ]
        })
        .flatten()
        .collect::<Vec<_>>();
    run.sinks.silence(&prefixes);
    let left = held(&run, true);
    assert!(
        left.iter().all(Vec::is_empty),
        "keys still held after Panic, by slot: {left:?}"
    );
    (std::mem::take(&mut run.sinks), folds)
}

/// Every tile goes dark without a drain: the Keys layers let go, the keyboard lets up, the Looper
/// clears its loop, Life's cells are pressed out, the Sequencer, playing every tile again for a
/// lap, has its pages cleared as they come round, the wanderer's layer turns dark Keys, and the
/// queues run out.
fn finish(run: &mut Run) {
    let key = format!("layers.{SEQUENCER}.link.triggerProbabilityMode");
    super::changes::menu_pick_value(&mut run.runner, &key, "full");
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
    for (channel, note) in run.runner.keyboard_keys() {
        run.midi_note("dark", channel, note, 0);
    }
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
    }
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
    run.runner.select_layer_behavior(WANDERER, "keys").unwrap();
    for offset in 0..16 * STEP {
        run.pulse(&format!("drain+{offset}"));
    }
}

/// Seeds 1-12, or those `OCTESSERA_FUZZ_SEEDS` names: one seed, or a range such as `1-200`.
fn seeds() -> std::ops::RangeInclusive<u64> {
    let Ok(seeds) = std::env::var("OCTESSERA_FUZZ_SEEDS") else {
        return 1..=12;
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
                .map(|selected| scope.spawn(move || play(seed, selected).0))
                .collect::<Vec<_>>();
            let (first, folds) = play(seed, 0);
            assert!(
                folds > 0,
                "seed {seed}: Life's presses never waited for a step"
            );
            first.assert_all_ended(seed);
            for kind in ["Synth", "Sampler", "Drum", "Midi", "Fm"] {
                let count = first.starts.get(kind).copied().unwrap_or(0);
                assert!(
                    count > 0,
                    "seed {seed}: no {kind} start: {:?}",
                    first.starts
                );
            }
            assert!(first.cuts > 0, "seed {seed}: no end cut a One-Shot");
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
