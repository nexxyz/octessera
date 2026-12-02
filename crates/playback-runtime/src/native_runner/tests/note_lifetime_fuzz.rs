//! Seeded note lifetimes: random tile frames on three Keys layers and a plain one, a Looper, a
//! paged Sequencer and a Life whose presses play at its next step, with sparse Link, instrument,
//! stamp, mute, behavior and transport changes made through the menu, bindings, the gate page
//! and shortcut, Panic and Notes In, with one seed in four, drawn apart from its other options,
//! paced by an external MIDI clock, and reads on either clock now and then carrying several
//! pulses, up to two steps of 1/16, plus instrument, Play Transpose, tempo, Step Rate
//! and patch-load changes, some fingers through the real grid input with one Fn layer switch per
//! seed that lets them all up at once, a Looper finger held across steps, a fixed schedule of the
//! rarer events, and a last layer running a self-animating behavior on a slot of its own. While it
//! plays every held key must have something behind it that can still end it: its own tile or lane
//! lit, a queued release or a Notes In key; every live key a lit tile, finger or key held down by
//! the script; every settled tile
//! of a Keys layer alone on its Hold instrument must hold its key; the plain layer, whose On waits
//! and repeats on some seeds, must hold exactly the keys of the tiles it lit, at each of its
//! steps; and no note may be longer than any Gate, Duration or Arp turn allows. At the end every
//! tile goes dark and the queues run out, every key is released, no Arp pool, live key or Delay
//! queue keeps anything, a tail of eight steps sounds nothing, every held note ended once per
//! start, the phases that may return early got through, none of it depends on which layer is
//! selected, and the same script with every read carrying one pulse plays each voice's starts and
//! ends alike within each call of the script. An Off row sent nowhere or to another instrument, and Prob Note Off with every
//! trigger dropped, leave keys sounding by design until the drain that puts them back; otherwise
//! every layer keeps its Off row on note off, on the instrument its other rows play, and scans in
//! mono lanes, or on every third seed layer 1 and the Sequencer in poly lanes whose pitch varies
//! only from lane to lane, so no note hangs by design.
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

mod alone;
mod bounds;
mod changes;
mod fingers;
mod live;
mod pools;
mod schedule;
mod script;
mod settled;
mod setup;
mod sinks;

use super::*;
use crate::native_runner::held_keys::Sound;
use crate::protocol::ClockArrival;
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
    /// How many pulses each clock read carries, drawn apart from the script's other choices.
    reads: Rng,
    /// Whether reads may carry several pulses: the run that plays every pulse alone must sound
    /// the same, step by step.
    batches: bool,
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
    /// The pulse since which each held key, as (slot, pitch, pad), has had nothing behind it, with
    /// the press that last struck it.
    unbacked: BTreeMap<(u8, u8, Option<u8>), (u64, u64)>,
    /// The pulse since which each key in a layer's Arp pool, as (layer, slot, pitch, pad), has
    /// had nothing down behind it.
    unbacked_arp: BTreeMap<(usize, u8, u8, Option<u8>), u64>,
    /// The keys, as (layer, slot, pitch, pad), each layer's Arp pools let go of on a release, and
    /// those a restamp dropped, since each was last seen in its pool.
    arp_let_go: BTreeSet<(usize, u8, u8, Option<u8>)>,
    arp_restamped: BTreeSet<(usize, u8, u8, Option<u8>)>,
    /// The instruments each layer's rows played when the drains were last taken.
    rows: [u16; LAYER_COUNT],
    /// Each layer's pitch table, built at most once per check.
    pitches: RefCell<[Option<Pitches>; LAYER_COUNT]>,
    pulses: u64,
    /// Whether this run checks what it plays: only the runs with layer 1 selected do, batched and
    /// one pulse at a time, as the others must play exactly the same.
    checks: bool,
    /// Whether the pulses come from an external MIDI clock.
    external: bool,
    /// The step the script plays, for the plain layer's checks at its own steps.
    step: usize,
    /// The tiles a finger holds through the real grid input, each with the layer that took it.
    fingers: BTreeMap<usize, usize>,
    /// Whether this seed's one Fn layer switch over held fingers has come.
    switched: bool,
    /// The Looper tile a finger holds down across steps.
    looper_held: Option<(usize, usize)>,
    /// The keyboard keys down, as (channel, note).
    keyboard: BTreeSet<(u8, u8)>,
    /// How often the phases the floors count got through.
    counts: Counts,
    clock: std::time::Instant,
    /// When the script's clock started, which the sinks time every event from.
    origin: std::time::Instant,
    /// Where the internal clock is, in nanoseconds since `origin`, at the tempo of each read.
    nanos: f64,
    seed: u64,
    selected: usize,
    /// Where the script is, for a failure's report.
    stage: String,
}

/// How often each phase that may return early got through: full chords, loads of another patch
/// and Arp turns in the Arp phase.
#[derive(Default)]
struct Counts {
    chords: usize,
    other_loads: usize,
    arp_turns: usize,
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
        self.unsettle_queued_offs();
    }

    fn input(&mut self, at: &str, input: Value) {
        let messages = device_input(&mut self.runner, input);
        self.hear(at, &messages);
    }

    /// Watches the births of a call that drains no layer.
    fn watch_births(&mut self, drains_before: usize, shared: sinks::Holders) {
        self.sinks.watch_births =
            (self.checks && self.runner.test_layer_drains.len() == drains_before).then_some(shared);
    }

    fn press(&mut self, at: &str, layer: usize, input: DeviceInput) {
        self.runner.held_keys.trace.struck.clear();
        let drains = self.runner.test_layer_drains.len();
        let shared = sinks::holders(&self.runner);
        // A finger-up lets the tile's live keys up on the layer that took the press, as the grid
        // does, whatever the layer plays now.
        if let DeviceInput::GridRelease { x, y } = input {
            self.runner.let_up_live_tile(x, y, &[layer]);
        }
        // A behavior action runs as a bound click runs it.
        let result = match input {
            DeviceInput::BehaviorAction(action) => self
                .runner
                .trigger_layer_behavior_action_result(layer, action.action_type),
            input => self.runner.layer_engine_input_result(layer, input),
        }
        .unwrap();
        let messages = self
            .runner
            .messages_with_layer_input_result(layer, result)
            .unwrap();
        self.watch_births(drains, shared);
        self.hear(at, &messages);
    }

    /// One pulse.
    fn pulse(&mut self, at: &str) {
        self.clock_read(at, 1);
    }

    /// The next of `left` pulses still to play this step: one, or now and then a read of
    /// several at once, up to two steps of 1/16, as a late catch-up on the internal clock or a
    /// batched read of an external one brings them. A read stays under a beat, past which it
    /// would strike nothing by design. Returns how many it played.
    fn step_pulses(&mut self, at: &str, left: u32) -> u32 {
        let pulses = if self.batches && self.reads.chance(10) {
            (2 + self.reads.below(11) as u32).min(left)
        } else {
            1
        };
        self.clock_read(at, pulses);
        pulses
    }

    /// `pulses` pulses in one message, with the held keys checked at every step of 1/16 and the
    /// plain layer at each of its own steps. A message of several pulses, or that plays two steps
    /// of one layer, may end what it started, so its births go unwatched. The sinks time what it
    /// plays from its first pulse: on the internal clock where the tempo puts it, on an external
    /// one at its first clock's arrival.
    fn clock_read(&mut self, at: &str, pulses: u32) {
        let pulse = std::time::Duration::from_micros(20_833);
        let arrival = ClockArrival {
            at: self.clock + pulse,
            apart: pulse,
        };
        self.sinks.stamp = if self.external {
            (arrival.at - self.origin).as_nanos() as u64
        } else {
            self.nanos.round() as u64
        };
        let beat_pulses = crate::timing_units::BEAT_PULSES as f64;
        self.nanos += f64::from(pulses) * 60e9 / (beat_pulses * self.runner.clock_bpm());
        self.clock += pulse * pulses;
        let checks_before = self.pulses / CHECK_PULSES;
        self.pulses += u64::from(pulses);
        self.runner.test_set_display_time(self.clock);
        let message = if self.external {
            HostMessage::MidiRealtimeClock {
                pulses,
                arrival: Some(arrival),
            }
        } else {
            HostMessage::TransportPulseStep {
                pulses,
                source: SyncSource::Internal,
                at_ppqn_pulse: None,
                request_snapshot: Some(false),
            }
        };
        let ticks = self.runner.transport.layer_ticks.clone();
        let drains = self.runner.test_layer_drains.len();
        let shared = sinks::holders(&self.runner);
        let turns = self.arp_turn_places();
        self.runner.held_keys.trace.struck.clear();
        self.sinks.swung_from = Some(self.runner.transport.swung_ppqn_pulse);
        let messages = self.runner.send(message).unwrap();
        let after = &self.runner.transport.layer_ticks;
        // A read of several pulses plays at once what fell due across them, so a note may start
        // and end in it.
        let steps_twice = pulses > 1
            || ticks
                .iter()
                .zip(after)
                .any(|(before, after)| after.saturating_sub(*before) > 1);
        let plain_stepped = ticks.get(PLAIN) != after.get(PLAIN);
        self.watch_births(drains, shared);
        if steps_twice {
            self.sinks.watch_births = None;
        }
        self.hear(at, &messages);
        self.sinks.stamp = self.now_nanos();
        let moved = turns
            .iter()
            .zip(self.arp_turn_places())
            .filter(|(before, after)| **before != *after)
            .count();
        self.counts.arp_turns += moved;
        if self.pulses / CHECK_PULSES != checks_before {
            self.check_keys(at, false);
        }
        if plain_stepped {
            self.check_plain(self.step);
        }
    }

    /// Where the script's clock is, in nanoseconds since `origin`, which the sinks time the calls
    /// between clock reads at.
    fn now_nanos(&self) -> u64 {
        if self.external {
            (self.clock - self.origin).as_nanos() as u64
        } else {
            self.nanos.round() as u64
        }
    }

    /// Where each pool with keys in it plays its next turn, which each turn moves on.
    fn arp_turn_places(&self) -> Vec<Option<crate::native_runner::link_arp_clock::ArpTime>> {
        self.runner
            .link_arp
            .pools
            .iter()
            .flatten()
            .map(|pool| pool.next.filter(|_| !pool.keys.is_empty()))
            .collect()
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
        if velocity > 0 {
            self.keyboard.insert((channel, note));
        } else {
            self.keyboard.remove(&(channel, note));
        }
    }

    /// A keyboard key on its layer's Live Inst, which releases its pitch on that slot for every
    /// source.
    fn notes_in(&mut self, at: &str, channel: u8, note: u8, velocity: u8) {
        let slot = self
            .runner
            .layers
            .get(usize::from(channel))
            .and_then(|layer| layer.link.live_target());
        self.midi_note(at, channel, note, velocity);
        if let Some(slot) = slot {
            self.unsettle_slot(slot);
        }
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
        if lit {
            self.lift_elsewhere(at, Some(layer), index, step);
        }
        self.forget_pitches();
        self.lit[layer][index] = lit;
        let slot = self.keys_slot(layer);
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
        // Now and then a finger goes down through the real grid input, and comes up through it.
        let real = if lit {
            self.rng.chance(8)
        } else {
            self.fingers.get(&index) == Some(&layer)
        };
        if real {
            self.finger(at, layer, index, lit);
            return;
        }
        let (x, y) = (index % GRID_WIDTH, index / GRID_WIDTH);
        let input = if lit {
            DeviceInput::GridPress { x, y }
        } else {
            DeviceInput::GridRelease { x, y }
        };
        self.press(at, layer, input);
    }

    /// One finger holds a tile: before tile `index` goes down on `layer`, or on another layer
    /// with `layer` none, every other Keys layer holding it lets it go.
    fn lift_elsewhere(&mut self, at: &str, layer: Option<usize>, index: usize, step: usize) {
        if self
            .looper_held
            .is_some_and(|(x, y)| y * GRID_WIDTH + x == index)
        {
            self.let_go_of_looper(at);
        }
        for other in (0..KEYS_LAYERS).filter(|other| Some(*other) != layer) {
            if self.lit[other][index] {
                self.set_tile(at, other, index, false, step);
            }
        }
    }

    /// Lets go of the Looper tile a finger held across steps.
    fn let_go_of_looper(&mut self, at: &str) {
        if let Some((x, y)) = self.looper_held.take() {
            self.press(at, LOOPER, DeviceInput::GridRelease { x, y });
        }
    }

    /// The slot a Keys layer's tiles sound on: its Live Inst when it plays its presses live, at
    /// immediate quantize, else its On row's.
    pub(super) fn keys_slot(&self, layer: usize) -> usize {
        let link = &self.runner.layers[layer].link;
        let step = self.runner.layer_behavior_config(layer)["quantize"] == "step";
        if self.runner.layers[layer].engine.behavior() == NativeBehavior::Keys && !step {
            link.live_slot
        } else {
            link.activate_slot
        }
    }

    /// Moves each Keys layer's held tiles to a new frame now and then, fully dark a third of
    /// the time, on a few columns and rows only, so pitches and pads collide.
    fn frames(&mut self, step: usize) {
        self.let_go_of_looper(&format!("{step}.{LOOPER}"));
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
                self.lift_elsewhere(&at, None, y * GRID_WIDTH + x, step);
                self.press(&at, layer, DeviceInput::GridPress { x, y });
                // Now and then the Looper's finger stays down into the next step.
                if layer == LOOPER && self.rng.chance(30) {
                    self.looper_held = Some((x, y));
                } else {
                    self.press(&at, layer, DeviceInput::GridRelease { x, y });
                }
            }
        }
        // Presses in one corner of Life, so some grow into blocks and blinkers.
        for _ in 0..self.rng.below(4) {
            let (x, y) = (self.rng.below(4) as usize, 4 + self.rng.below(4) as usize);
            let at = format!("{step}.{LIFE}");
            self.lift_elsewhere(&at, None, y * GRID_WIDTH + x, step);
            self.press(&at, LIFE, DeviceInput::GridPress { x, y });
            self.press(&at, LIFE, DeviceInput::GridRelease { x, y });
        }
    }
}

/// The name the sinks give the voice `sound` plays.
fn voice_name(sound: &crate::native_runner::held_keys::Sound) -> String {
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
