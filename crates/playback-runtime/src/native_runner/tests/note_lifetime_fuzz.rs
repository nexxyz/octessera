//! Seeded note lifetimes: random tile frames on three Keys layers and a plain one, a Looper, a
//! paged Sequencer and a Life whose presses play at its next step, with sparse Link, instrument,
//! stamp, mute, behavior and transport changes made through the menu, bindings, the gate page
//! and shortcut, Panic and Notes In, with every fourth seed paced by an external MIDI clock,
//! plus instrument, Play Transpose, tempo and patch-load changes, a fixed schedule of the rarer
//! events, and a last layer running a self-animating behavior on a slot of its own. While it
//! plays every held key must have something behind it that can still end it: its own tile or
//! lane lit, a queued release, a Notes In key or an Arp key; every settled tile of a Keys layer
//! alone on its Hold instrument must hold its key; and the plain layer must hold exactly the keys
//! of the tiles it lit. At the end every tile goes dark and the queues run out, every key is
//! released, every held note ended once per start, and none of it depends on which layer is
//! selected. Every layer keeps its Off row on note off, on the instrument its other rows play, and
//! scans in mono lanes, or on every third seed layer 1 and the Sequencer in poly lanes whose pitch
//! varies only from lane to lane, so no note hangs by design.
//!
//! Poly stacking is left out on purpose: a poly scan's Off releases the key of the tile it fires
//! on, so along a lane whose pitch or pad changes from tile to tile an earlier note keeps sounding
//! until an Off happens to land on its own pitch, which may be never. That is the designed
//! behavior, and no bound on held keys could tell it from a hang, so the only poly layers scan the
//! columns with X pitch off and one section on a padless Hold Synth, and no change, binding or
//! patch load moves them off that.
//!
//! `OCTESSERA_FUZZ_SEEDS` runs one seed (`7`) or a range of them (`1-200`) instead of seeds
//! 1-12.

mod bounds;
mod changes;
mod live;
mod script;
mod setup;
mod sinks;

use super::*;
use platform_core::DeviceInput;
use setup::{Frames, Rng, KEYS_LAYERS, LIFE, LOOPER, PLAIN, SEQUENCER};
use sinks::Sinks;
use std::collections::BTreeMap;

const STEP: u32 = 24;
/// Pulses between two checks of the held keys: a step at 1/16.
const CHECK_PULSES: u64 = 6;

struct Run {
    runner: NativeRunner,
    sinks: Sinks,
    rng: Rng,
    lit: Frames,
    /// The step each lit tile of a Keys layer was pressed at, since anything could last have
    /// moved its key; the plain layer forgets only at a drain.
    armed: Frames<Option<usize>>,
    /// The step each dark tile of the plain layer was let go at.
    released: [Option<usize>; GRID_WIDTH * GRID_HEIGHT],
    /// The pulse since which each held key, as (slot, pitch, pad), has had nothing behind it.
    unbacked: BTreeMap<(u8, u8, Option<u8>), u64>,
    pulses: u64,
    /// Whether the pulses come from an external MIDI clock.
    external: bool,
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

    /// One pulse, with the held keys checked at every step of 1/16.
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
        if self.pulses.is_multiple_of(CHECK_PULSES) {
            self.check_keys(at);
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

    /// Presses or lets go of a Keys layer's tile, keeping what the checks know of it.
    fn set_tile(&mut self, at: &str, layer: usize, index: usize, lit: bool, step: usize) {
        self.lit[layer][index] = lit;
        let slot = self.runner.layers[layer].link.activate_slot;
        let settles = lit && !self.transposed_otherwise(layer, slot);
        self.armed[layer][index] = settles.then_some(step);
        if layer == PLAIN {
            self.released[index] = (!lit).then_some(step);
        } else if !lit {
            // A tile's Off releases its pitch, so it also ends the note of every lit tile that
            // plays the same pitch.
            let pitch = self.pitch_of(layer, index);
            for other in 0..GRID_WIDTH * GRID_HEIGHT {
                if self.armed[layer][other].is_some() && self.pitch_of(layer, other) == pitch {
                    self.armed[layer][other] = None;
                }
            }
        }
        let (x, y) = (index % GRID_WIDTH, index / GRID_WIDTH);
        let input = if lit {
            DeviceInput::GridPress { x, y }
        } else {
            DeviceInput::GridRelease { x, y }
        };
        self.press(at, layer, input);
    }

    /// Forgets which Keys tiles are settled, after anything that may have ended or moved their
    /// keys; `drain` also forgets the plain layer's.
    fn unsettle(&mut self, drain: bool) {
        for layer in (0..KEYS_LAYERS).filter(|layer| drain || *layer != PLAIN) {
            self.armed[layer] = [None; GRID_WIDTH * GRID_HEIGHT];
        }
    }

    /// What decides how each Keys layer's tiles sound: its behavior, Link and bindings, and its
    /// instrument, mute and Play Transpose; and the keys that instrument holds, which a drain from
    /// another layer's change may end.
    fn fingerprints(&self) -> Vec<String> {
        (0..KEYS_LAYERS)
            .map(|index| {
                let layer = &self.runner.layers[index];
                let slot = layer.link.activate_slot;
                let instrument = self.runner.instruments.get(slot).map(|instrument| {
                    (
                        instrument.kind,
                        instrument.note_behavior,
                        instrument.note_off_cuts,
                        instrument.midi_output_channel(),
                    )
                });
                let mut held = self.runner.held_keys.held(slot as u8);
                held.sort_unstable();
                format!(
                    "{} {:?} {:?} {:?} {} {} {:?}",
                    layer.behavior_id,
                    layer.link,
                    layer.param_mods,
                    instrument,
                    self.runner.instrument_muted(slot),
                    self.runner.play_transpose_offset_for_layer(index),
                    held
                )
            })
            .collect()
    }

    /// Forgets which tiles are settled on the Keys layers whose sound `before` no longer
    /// describes, and on those that play the instrument of a Notes In `channel`.
    fn unsettle_changed(&mut self, before: &[String], channel: Option<u8>) {
        let now = self.fingerprints();
        for layer in 0..KEYS_LAYERS {
            let slot = self.runner.layers[layer].link.activate_slot;
            if before[layer] != now[layer]
                || channel.is_some_and(|channel| usize::from(channel) == slot)
            {
                self.armed[layer] = [None; GRID_WIDTH * GRID_HEIGHT];
            }
        }
    }

    /// A keyboard key, which releases its pitch on its slot for every source.
    fn notes_in(&mut self, at: &str, channel: u8, note: u8, velocity: u8) {
        self.midi_note(at, channel, note, velocity);
        let before = self.fingerprints();
        self.unsettle_changed(&before, Some(channel));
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
                    self.set_tile(&format!("{step}.{layer}"), layer, index, wanted, step);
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
