//! Seeded note lifetimes: random tile frames on three Keys layers and a plain one, a Looper, a
//! paged Sequencer and a Life whose presses play at its next step, with sparse Link, instrument,
//! stamp, mute, behavior and transport changes made through the menu, bindings, the gate page
//! and shortcut, Panic and Notes In, with every fourth seed paced by an external MIDI clock,
//! plus instrument, Play Transpose, tempo and patch-load changes, and a last layer running a
//! self-animating behavior on a slot of its own. While it plays no slot may hold more keys than
//! its lit tiles and pending events account for, and the plain layer must hold a key for every
//! tile it lit; at the end every tile goes dark and the queues run out, every key is released,
//! every held note ended once per start, and none of it depends on which layer is selected.
//! Every layer keeps its Off row on note off, on the instrument its other rows play, and scans
//! in mono lanes, or on every third seed the Sequencer in poly lanes whose pitch varies only from
//! lane to lane, so no note hangs by design.
//!
//! Poly stacking is left out on purpose: a poly scan's Off releases the key of the tile it fires
//! on, so along a lane whose pitch or pad changes from tile to tile an earlier note keeps sounding
//! until an Off happens to land on its own pitch, which may be never. That is the designed
//! behavior, and no time bound on held keys could tell it from a hang, so the only poly layer is
//! the Sequencer on a column scan with X pitch off, one section and a padless Hold Synth, and no
//! change, binding or patch load moves it off that.
//!
//! `OCTESSERA_FUZZ_SEEDS` runs one seed (`7`) or a range of them (`1-200`) instead of seeds
//! 1-12.

mod bounds;
mod changes;
mod live;
mod setup;
mod sinks;

use super::*;
use platform_core::DeviceInput;
use setup::{fuzz_runner, Frames, Rng, KEYS_LAYERS, LIFE, LOOPER, PLAIN, SEQUENCER, WANDERER};
use sinks::Sinks;

const STEP: u32 = 24;
const STEPS: usize = 160;

struct Run {
    runner: NativeRunner,
    sinks: Sinks,
    rng: Rng,
    lit: Frames,
    /// The step each lit tile of the plain layer was pressed at since the last drain.
    armed: [Option<usize>; GRID_WIDTH * GRID_HEIGHT],
    /// Notes In keys down, as (channel, note).
    keyboard: Vec<(u8, u8)>,
    /// The pulse since which each slot has held more keys than its backing.
    over_since: [Option<u64>; INSTRUMENT_COUNT],
    pulses: u64,
    /// Whether the pulses come from an external MIDI clock.
    external: bool,
    poly: bool,
    clock: std::time::Instant,
    seed: u64,
    selected: usize,
    /// Where the script is, for a failure's report.
    stage: String,
}

/// A failure names the seed, the selected layer, where the script was and the last sink lines.
impl Drop for Run {
    fn drop(&mut self) {
        if std::thread::panicking() {
            let lines = &self.sinks.lines;
            let tail = &lines[lines.len().saturating_sub(30)..];
            eprintln!(
                "note lifetime fuzz: seed {} with layer {} selected failed at {}; its last sink \
                 lines:\n{}",
                self.seed,
                self.selected,
                self.stage,
                tail.join("\n")
            );
        }
    }
}

impl Run {
    fn hear(&mut self, at: &str, messages: &[RunnerMessage]) {
        self.sinks.hear(&self.runner, at, messages);
    }

    fn input(&mut self, at: &str, input: Value) {
        let messages = device_input(&mut self.runner, input);
        self.hear(at, &messages);
    }

    fn press(&mut self, at: &str, layer: usize, input: DeviceInput) {
        let result = self.runner.layer_engine_input_result(layer, input).unwrap();
        let messages = self
            .runner
            .messages_with_layer_input_result(layer, result)
            .unwrap();
        self.hear(at, &messages);
    }

    fn pulse(&mut self, at: &str) {
        self.clock += std::time::Duration::from_micros(20_833);
        self.pulses += 1;
        self.runner.test_set_display_time(self.clock);
        let message = if self.external {
            HostMessage::MidiRealtimeClock { pulses: 1 }
        } else {
            HostMessage::TransportPulseStep {
                pulses: 1,
                source: SyncSource::Internal,
                at_ppqn_pulse: None,
                request_snapshot: Some(false),
            }
        };
        let messages = self.runner.send(message).unwrap();
        self.hear(at, &messages);
    }

    /// A pulse of the dark ending, still under the bound at every step.
    fn finishing_pulse(&mut self, at: &str) {
        self.pulse(at);
        if self.pulses.is_multiple_of(u64::from(STEP)) {
            self.check_bound(at);
        }
    }

    fn midi_note(&mut self, at: &str, channel: u8, note: u8, velocity: u8) {
        let messages = self
            .runner
            .send_midi_note(crate::runtime::MidiNote {
                channel,
                note,
                velocity,
            })
            .unwrap();
        self.hear(at, &messages);
    }

    /// Moves each Keys layer's held tiles to a new frame now and then, fully dark a third of
    /// the time, on a few columns and rows only, so pitches and pads collide.
    fn frames(&mut self, step: usize) {
        for layer in 0..KEYS_LAYERS {
            if !self.rng.chance(50) {
                continue;
            }
            let dark = self.rng.chance(35);
            let full = !dark && self.rng.chance(10);
            for index in 0..GRID_WIDTH * GRID_HEIGHT {
                let (x, y) = (index % GRID_WIDTH, index / GRID_WIDTH);
                let wanted = full || !dark && x % 3 != 1 && y < 4 && self.rng.chance(20);
                if wanted != self.lit[layer][index] {
                    self.lit[layer][index] = wanted;
                    if layer == PLAIN {
                        self.armed[index] = wanted.then_some(step);
                    }
                    let input = if wanted {
                        DeviceInput::GridPress { x, y }
                    } else {
                        DeviceInput::GridRelease { x, y }
                    };
                    self.press(&format!("{step}.{layer}"), layer, input);
                }
            }
        }
        for layer in [LOOPER, SEQUENCER] {
            if self.rng.chance(15) {
                let (x, y) = (self.rng.below(8) as usize, self.rng.below(4) as usize);
                let at = format!("{step}.{layer}");
                self.press(&at, layer, DeviceInput::GridPress { x, y });
                self.press(&at, layer, DeviceInput::GridRelease { x, y });
            }
        }
        // Presses in one corner of Life, so some grow into blocks and blinkers.
        for _ in 0..self.rng.below(4) {
            let (x, y) = (self.rng.below(4) as usize, 4 + self.rng.below(4) as usize);
            let at = format!("{step}.{LIFE}");
            self.press(&at, LIFE, DeviceInput::GridPress { x, y });
            self.press(&at, LIFE, DeviceInput::GridRelease { x, y });
        }
    }
}

/// Plays `seed`'s script with `selected` as the selected layer, checks that no key is left held,
/// and returns what the sinks heard and how many steps played Life's waiting presses.
fn play(seed: u64, selected: usize) -> (Sinks, usize) {
    let poly = seed.is_multiple_of(3);
    let mut folds = 0;
    let mut run = Run {
        runner: fuzz_runner(poly, seed),
        sinks: Sinks::default(),
        rng: Rng(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1),
        lit: [[false; GRID_WIDTH * GRID_HEIGHT]; KEYS_LAYERS],
        armed: [None; GRID_WIDTH * GRID_HEIGHT],
        keyboard: Vec::new(),
        over_since: [None; INSTRUMENT_COUNT],
        pulses: 0,
        external: seed % 4 == 1,
        poly,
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
        if run.rng.chance(25) {
            run.check_bound(&format!("{step}*"));
            run.change();
            let messages = run.runner.messages_without_snapshot().unwrap();
            run.hear(&format!("{step}*"), &messages);
        }
        if run.rng.chance(8) {
            run.transport_or_midi(step);
        }
        let waiting = run.runner.transport.transport == RuntimeTransportState::Playing
            && run.runner.layers[LIFE].engine.has_unplayed_presses();
        for offset in 0..STEP {
            run.pulse(&format!("{step}+{offset}"));
        }
        if waiting && !run.runner.layers[LIFE].engine.has_unplayed_presses() {
            folds += 1;
        }
        run.check_bound(&format!("step {step}"));
        run.check_plain(step);
    }
    run.stage = "finish".into();
    finish(&mut run);
    let held = (0..INSTRUMENT_COUNT as u8)
        .map(|slot| run.runner.held_keys.held(slot))
        .collect::<Vec<_>>();
    assert!(
        held.iter().all(Vec::is_empty),
        "keys still held, by slot: {held:?}"
    );
    (std::mem::take(&mut run.sinks), folds)
}

/// Every tile goes dark without a drain: the Keys layers let go, the keyboard lets up, the Looper
/// clears its loop, Life's cells are pressed out, the Sequencer's pages are cleared as they come
/// round, the wanderer's layer turns dark Keys, and the queues run out.
fn finish(run: &mut Run) {
    for layer in 0..KEYS_LAYERS {
        for index in 0..GRID_WIDTH * GRID_HEIGHT {
            if run.lit[layer][index] {
                let (x, y) = (index % GRID_WIDTH, index / GRID_WIDTH);
                run.press("dark", layer, DeviceInput::GridRelease { x, y });
            }
        }
    }
    for (channel, note) in std::mem::take(&mut run.keyboard) {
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
    // page turns every 8 of the layer's steps.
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
            run.finishing_pulse(&format!("page{round}+{offset}"));
        }
        dark_pulses += STEP;
        if dark_pulses > 2 * 8 * run.runner.step_pulses_for_layer(SEQUENCER) {
            break;
        }
    }
    // The wanderer never goes dark by itself: its layer becomes a dark Keys layer once the
    // others have drained.
    run.runner.select_layer_behavior(WANDERER, "keys").unwrap();
    for offset in 0..16 * STEP {
        run.finishing_pulse(&format!("drain+{offset}"));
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

#[test]
fn every_note_ends_once_its_tiles_go_dark_whichever_layer_is_selected() {
    let mut starts = std::collections::BTreeMap::new();
    let mut cuts = 0;
    for seed in seeds() {
        let (first, folds) = play(seed, 0);
        assert!(
            folds > 0,
            "seed {seed}: Life's presses never waited for a step"
        );
        first.assert_all_ended(seed);
        for (kind, count) in &first.starts {
            *starts.entry(kind.clone()).or_insert(0) += count;
        }
        cuts += first.cuts;
        for selected in 1..LAYER_COUNT.min(6) {
            let (other, _) = play(seed, selected);
            let difference = first
                .lines
                .iter()
                .zip(&other.lines)
                .position(|(a, b)| a != b);
            assert!(
                first.lines == other.lines,
                "seed {seed}: layer {selected} selected plays otherwise from {:?}: {:?} vs {:?}",
                difference,
                difference.map(|line| &first.lines[line]),
                difference.map(|line| &other.lines[line]),
            );
        }
    }
    if seeds().count() >= 12 {
        for kind in ["Synth", "Sampler", "Drum", "Midi", "Fm"] {
            let count = starts.get(kind).copied().unwrap_or(0);
            assert!(count > 0, "no {kind} start in any seed: {starts:?}");
        }
        assert!(cuts > 0, "no end cut a One-Shot in any seed");
    }
}
