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
mod schedule;
mod script;
mod settled;
mod setup;
mod sinks;

use super::*;
use crate::native_runner::held_keys::Sound;
use platform_core::DeviceInput;
use setup::{Frames, Rng, KEYS_LAYERS, LIFE, LOOPER, PLAIN, SEQUENCER};
use sinks::Sinks;
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};

const STEP: u32 = 24;
/// Pulses between two checks of the held keys: a step at 1/16.
const CHECK_PULSES: u64 = 6;
const TILES: usize = GRID_WIDTH * GRID_HEIGHT;

/// Each tile's pitch under a layer's Link, or none where it plays no note.
type Pitches = [Option<u8>; TILES];

struct Run {
    runner: NativeRunner,
    sinks: Sinks,
    rng: Rng,
    lit: Frames,
    /// The step each lit tile of a Keys layer was pressed at, since anything could last have
    /// moved its key; the plain layer forgets only at a drain.
    armed: Frames<Option<usize>>,
    /// Whether each Keys layer played its instrument alone when last looked at.
    alone: [bool; KEYS_LAYERS],
    /// How many settled tiles of each Keys layer the checks have found holding their keys.
    settled_checks: [usize; KEYS_LAYERS],
    /// How many tiles of each Keys layer the alone phase's dark row found holding their keys.
    row_checks: [usize; KEYS_LAYERS],
    /// The step each dark tile of the plain layer was let go at.
    released: [Option<usize>; TILES],
    /// The pulse since which each held key, as (slot, pitch, pad), has had nothing behind it.
    unbacked: BTreeMap<(u8, u8, Option<u8>), u64>,
    /// The instruments a layer has played since their last drain while its On waited longer than
    /// its Off, as a bit mask: a note there may come out held by design, its Off played before its
    /// On, until the next Off of its key.
    excused: u16,
    /// The instruments each layer's rows played when the drains were last taken.
    rows: [u16; LAYER_COUNT],
    /// Each layer's pitch table, built at most once per check.
    pitches: RefCell<[Option<Pitches>; LAYER_COUNT]>,
    pulses: u64,
    /// Whether this run checks what it plays: only the run with layer 1 selected does, as the
    /// others must play exactly the same.
    checks: bool,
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

    /// Watches the births of a call that drains no layer.
    fn watch_births(&mut self, drains_before: usize, shared: sinks::Shared) {
        self.sinks.watch_births =
            (self.checks && self.runner.test_layer_drains.len() == drains_before).then_some(shared);
    }

    /// The voices two or more held keys sound now, which a release of either ends together, and
    /// those of held keys from another Play Transpose than a layer on their instrument plays now,
    /// whose voice a new key may take up, so their strike or release ends both.
    fn shared_voices(&self) -> sinks::Shared {
        let mut seen = BTreeSet::new();
        let shared = (0..INSTRUMENT_COUNT as u8)
            .flat_map(|slot| self.runner.held_keys.keys_of(slot))
            .filter(|(_, _, holds, ..)| *holds)
            .map(|(_, sound, ..)| voice_name(&sound))
            .filter(|voice| !seen.insert(voice.clone()))
            .collect();
        let mut transposed = BTreeSet::new();
        for slot in 0..INSTRUMENT_COUNT {
            let offsets = (0..LAYER_COUNT)
                .filter(|layer| self.plays(*layer, slot))
                .map(|layer| i16::from(self.runner.play_transpose_offset_for_layer(layer)))
                .collect::<Vec<_>>();
            for (pitch, sound, holds, ..) in self.runner.held_keys.keys_of(slot as u8) {
                let (Sound::Audio { note, .. } | Sound::Midi { note, .. }) = sound else {
                    continue;
                };
                let offset = i16::from(note) - i16::from(pitch);
                if holds && offsets.iter().any(|layer| *layer != offset) {
                    transposed.insert(voice_name(&sound));
                }
            }
        }
        sinks::Shared { shared, transposed }
    }

    fn press(&mut self, at: &str, layer: usize, input: DeviceInput) {
        let drains = self.runner.test_layer_drains.len();
        let shared = self.shared_voices();
        let result = self.runner.layer_engine_input_result(layer, input).unwrap();
        let messages = self
            .runner
            .messages_with_layer_input_result(layer, result)
            .unwrap();
        self.watch_births(drains, shared);
        self.hear(at, &messages);
    }

    /// One pulse, with the held keys checked at every step of 1/16. A pulse that plays two
    /// steps of one layer may end on its second what it started on its first, so its births go
    /// unwatched.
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
        let ticks = self.runner.transport.layer_ticks.clone();
        let drains = self.runner.test_layer_drains.len();
        let shared = self.shared_voices();
        let messages = self.runner.send(message).unwrap();
        let steps_twice = ticks
            .iter()
            .zip(&self.runner.transport.layer_ticks)
            .any(|(before, after)| after.saturating_sub(*before) > 1);
        self.watch_births(drains, shared);
        if steps_twice {
            self.sinks.watch_births = None;
        }
        self.hear(at, &messages);
        if self.pulses.is_multiple_of(CHECK_PULSES) {
            self.check_keys(at, false);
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

    /// A keyboard key, which releases its pitch on its slot for every source.
    fn notes_in(&mut self, at: &str, channel: u8, note: u8, velocity: u8) {
        self.midi_note(at, channel, note, velocity);
        self.unsettle_slot(usize::from(channel));
    }

    /// `layer`'s pitch for tile `index` under its Link now, before Play Transpose.
    fn pitch_of(&self, layer: usize, index: usize) -> Option<u8> {
        let mut tables = self.pitches.borrow_mut();
        tables[layer].get_or_insert_with(|| self.pitch_table(layer))[index]
    }

    fn forget_pitches(&self) {
        *self.pitches.borrow_mut() = [None; LAYER_COUNT];
    }

    /// Presses or lets go of a Keys layer's tile, keeping what the checks know of it.
    fn set_tile(&mut self, at: &str, layer: usize, index: usize, lit: bool, step: usize) {
        self.forget_pitches();
        self.lit[layer][index] = lit;
        let slot = self.runner.layers[layer].link.activate_slot;
        // A Keys tile pressed while stopped lights silently and stays silent once Play resumes.
        let playing = self.runner.transport.transport == RuntimeTransportState::Playing;
        // A waiting Off of its pitch ends its note when it lands, as plain events do.
        let cut = self
            .pitch_of(layer, index)
            .is_some_and(|pitch| self.queued(slot, pitch));
        let settles = lit && playing && !cut && !self.transposed_otherwise(layer, slot);
        self.armed[layer][index] = settles.then_some(step);
        if layer == PLAIN {
            self.released[index] = (!lit).then_some(step);
        } else if !lit {
            // A tile's Off releases its pitch, so it also ends the note of every lit tile that
            // plays the same pitch.
            let pitch = self.pitch_of(layer, index);
            for other in 0..TILES {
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

    /// Moves each Keys layer's held tiles to a new frame now and then, fully dark a third of
    /// the time, on a few columns and rows only, so pitches and pads collide.
    fn frames(&mut self, step: usize) {
        for layer in 0..KEYS_LAYERS {
            if !self.rng.chance(50) {
                continue;
            }
            let dark = self.rng.chance(35);
            let full = !dark && self.rng.chance(10);
            for index in 0..TILES {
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

/// The name the sinks give the voice `sound` plays.
fn voice_name(sound: &crate::native_runner::held_keys::Sound) -> String {
    use crate::native_runner::held_keys::Sound;
    match sound {
        Sound::Audio { channel, note, .. } => format!("a{channel}.{note}"),
        Sound::Midi { channel, note, .. } => format!("m{channel}.{note}"),
        Sound::Drum(hit) | Sound::Sample(hit) => {
            format!("t{}.{}.{}", hit.instrument_slot, hit.voice, hit.tile)
        }
    }
}

/// The voices every remembered key sounds.
fn remembered_voices(runner: &NativeRunner) -> BTreeSet<String> {
    (0..INSTRUMENT_COUNT as u8)
        .flat_map(|slot| runner.held_keys.keys_of(slot))
        .map(|(_, sound, ..)| voice_name(&sound))
        .collect()
}
