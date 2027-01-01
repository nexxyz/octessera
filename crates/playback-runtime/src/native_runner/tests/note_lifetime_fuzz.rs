//! Seeded note lifetimes: random tile frames on three Keys layers and a plain one, a Looper, a
//! paged Sequencer and a Life whose presses play at its next step, with sparse Link, instrument,
//! stamp, mute, behavior and transport changes made through the menu, bindings, the gate page and
//! shortcut, Panic and Notes In, its pedal and All Notes Off included, with one seed in four, drawn
//! apart from its other options, paced by an external MIDI clock, and reads on either clock now and
//! then carrying several pulses, up to two steps of 1/16, plus instrument, Play Transpose, tempo,
//! Step Rate and patch-load changes, some fingers through the real grid input with one Fn layer
//! switch per seed that lets them all up at once, a Looper finger held across steps, a fixed
//! schedule of the rarer events, and a last layer running a self-animating behavior on a slot of
//! its own. While it plays every held key must have something behind it that can still end it: its
//! own tile or lane lit or held by a Notes In key or pedal, or a queued release; every live key a
//! lit tile, finger, key or pedal held down by the script; every settled tile of a Keys layer alone
//! on its Hold instrument must hold its key; the plain layer, whose On waits and repeats on some
//! seeds, must hold exactly the keys of the tiles it lit, at each of its steps; and no note may be
//! longer than any Gate, Duration or Arp turn allows. At the end every tile goes dark and the
//! queues run out, every key is released, nothing holds a tile, no Arp pool, live key or Delay
//! queue keeps anything, a tail of eight steps sounds nothing, every held note ended once per
//! start, the phases that may return early got through, none of it depends on which layer is
//! selected, and the same script with every read carrying one pulse plays each voice's starts and
//! ends alike within each call of the script. A third run of the script, uncompared, takes a few
//! long reads, catch-ups and stalls past a beat, under swing, a One-Shot MIDI Inst. and a keyboard
//! key held through them, with its MIDI out and Send MIDI copies through the runtime to the
//! product's sender schedule, under the same checks and dark ending: past a beat a read strikes
//! nothing before its last pulse, a catch-up strikes the One-Shot pressed before it, no One-Shot
//! MIDI note on the wire is longer or shorter than its Gate, and nothing is left sounding there.
//! Every run stops, MIDI Stop included, pauses with a change and a Keys tile press at rest, takes a
//! MIDI Start and a Continue while playing, as a DAW restarting its transport sends them, and a
//! resync, by Shift + Play on an external clock or one layer's Restart Layer tile, at least once,
//! and presses the Launch page's tiles at random, playing and paused: right after an external Start
//! the keys held are exactly those live keys hold; right after Stop and Panic no key is held, Stop
//! silences the internal audio and sends All Notes Off on each MIDI channel that sounded, on the
//! wire too, and Panic hands the host its Panic; Stop takes the wanderer's Bend lane bend back to
//! its slot's own bend but leaves a MIDI Inst. at its lane bend, sending it no bend; a restart of
//! the Looper lets go, by its next step, every key it held that the restart leaves dark; Pause
//! keeps exactly the keys a live key down on a layer without an Arp holds, also while time passes,
//! and a key let up then ends them, and what goes out agrees: nothing starts while paused, those
//! keys' notes sound on and the others' end. Clear Loop under a keyboard key for the replayed pad
//! ends the Sampler's sample. An Off row sent nowhere or to another instrument, and Always Note Off
//! off with every trigger dropped, leave keys sounding by design until the drain that puts them
//! back; otherwise every layer keeps its Off row on note off, on the instrument its other rows
//! play, and scans in mono lanes, or on every third seed layer 1 and the Sequencer in poly lanes
//! whose pitch varies only from lane to lane, so no note hangs by design. As no check expects such
//! a layer's keys to hold, a phase of its own after the last step presses a tile at intensity 0
//! beside a held one of its pitch, with the Off row sent nowhere.
//!
//! Poly stacking is left out on purpose: a poly scan's Off releases the key of the tile it fires
//! on, so along a lane whose pitch or pad changes from tile to tile an earlier note keeps sounding
//! until an Off happens to land on its own pitch, which may be never. That is the designed
//! behavior, and no bound on held keys could tell it from a hang, so the only poly layers scan the
//! columns with X pitch off and one section on a padless Hold Synth, and no change, binding or
//! patch load moves them off that.
//!
//! `OCTESSERA_FUZZ_SEEDS` runs one seed (`7`) or a range of them (`1-200`) instead of seeds
//! 1-16, one per wanderer.

mod alone;
mod arp_holders;
mod bends;
mod bounds;
mod changes;
mod clear_loop;
mod clock;
mod fingers;
mod keyboard;
mod launches;
mod live;
mod menu_edits;
mod page_turns;
mod pools;
mod rewinds;
mod run_comparison;
mod schedule;
mod script;
mod settled;
mod setup;
mod sinks;
mod transport;
mod wire;
mod wire_gates;
mod wire_notes;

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
    /// How many pulses each clock read carries and when its external clocks arrive, drawn apart
    /// from the script's other choices.
    reads: Rng,
    /// How the clock reads come.
    pace: Pace,
    /// On the stalling run, the runtime and timed sender its MIDI out goes through.
    wire: Option<wire::Wire>,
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
    unbacked_arp: BTreeMap<(usize, u8, u8, Pad), u64>,
    /// The keys, as (layer, slot, pitch, pad), a Reset Instrument dropped from each layer's Arp
    /// pools since each was last seen in its pool.
    arp_dropped: BTreeSet<(usize, u8, u8, Pad)>,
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
    /// The layers whose keyboard has its pedal down.
    pedals: [bool; LAYER_COUNT],
    /// How often the phases the floors count got through.
    counts: Counts,
    clock: std::time::Instant,
    /// How far `clock` moves on per pulse.
    pulse: std::time::Duration,
    /// When the script's clock started, which the sinks time every event from.
    origin: std::time::Instant,
    /// Where the internal clock is, in nanoseconds since `origin`, at the tempo of each read.
    nanos: f64,
    seed: u64,
    selected: usize,
    /// Where the script is, for a failure's report.
    stage: String,
}

/// How a run's clock reads come: some of several pulses, every pulse alone, which must sound the
/// same step by step, its clocks arriving at the same instants, or as the batched run with a few
/// long reads, catch-ups of 13 to 25 pulses and stalls of 26 to 40, whose presses but the last
/// pulse's strike nothing, uncompared.
#[derive(Clone, Copy, PartialEq)]
enum Pace {
    Batched,
    OneByOne,
    Stalling,
}

/// How often each phase that may return early got through: full chords, loads of another patch
/// and Arp turns in the Arp phase.
#[derive(Default)]
struct Counts {
    chords: usize,
    /// Tiles a pedal alone kept down, and keys that joined a finger on its tile.
    sustained: usize,
    shared_tiles: usize,
    other_loads: usize,
    arp_turns: usize,
    /// Long reads, of 13 pulses or more, made while playing.
    stall_reads: usize,
    /// One-Shot MIDI Inst. notes on slot 4 that long reads played.
    stall_one_shots: usize,
    /// Stalls past a beat on an external clock, and the notes their last beat struck before its
    /// last pulse.
    external_stalls: usize,
    last_beat_strikes: usize,
    /// Stops and Pauses that took, whose checks ran.
    stops: usize,
    pauses: usize,
    /// Stops that found the wanderer's slot held away from center by its Bend lane.
    lane_stops: usize,
    /// Stops that found the MIDI Inst.'s channel held away from its own bend by a lane.
    midi_lane_stops: usize,
    /// Stops after which the wire owed All Notes Off on some channel.
    wired_stops: usize,
    /// MIDI Starts and Continues while playing, resyncs that landed, and edits while paused.
    starts: usize,
    continues: usize,
    resyncs: usize,
    paused_edits: usize,
    /// Resyncs that restarted the Looper, whose let-go check ran, and those of them that landed
    /// with a replayed key held.
    looper_restarts: usize,
    looper_resyncs: usize,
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
    /// Hears a call other than a clock read, whose output the wire takes through the runtime. A
    /// clock read's output went through the runtime already: it is heard with `hear_unwired`, as
    /// handing it to the wire again would send it twice.
    fn hear(&mut self, at: &str, messages: &[RunnerMessage]) {
        if let Some(wire) = &mut self.wire {
            wire.ingest(messages);
        }
        self.hear_unwired(at, messages);
    }

    fn hear_unwired(&mut self, at: &str, messages: &[RunnerMessage]) {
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
        let runner = &mut self.runner;
        let result = match input {
            // The script's finger lets go as the grid's does: only of a tile nothing else holds.
            DeviceInput::GridRelease { x, y } => {
                let tile = y * GRID_WIDTH + x;
                if !runner.tile_holders.finger_up(layer, tile) {
                    return;
                }
                let released = runner.let_tile_go(layer, tile).unwrap();
                runner.pending_note_offs.extend(released);
                let messages = runner.messages_with_snapshot().unwrap();
                self.watch_births(drains, shared);
                self.hear(at, &messages);
                return;
            }
            // A behavior action runs as a bound click runs it.
            DeviceInput::BehaviorAction(action) => {
                runner.trigger_layer_behavior_action_result(layer, action.action_type)
            }
            input => {
                if let DeviceInput::GridPress { x, y } = input {
                    let tile = y * GRID_WIDTH + x;
                    runner.tile_holders.finger_down(layer, tile);
                }
                runner.layer_engine_input_result(layer, input, None)
            }
        }
        .unwrap();
        let messages = runner
            .messages_with_layer_input_result(layer, result)
            .unwrap();
        self.watch_births(drains, shared);
        self.hear(at, &messages);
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

    /// A keyboard key, which presses a tile of its layer, on the instrument the layer's hands play;
    /// its key-up releases the tile's pitch on that slot for every source.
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
        tables[layer].get_or_insert_with(|| self.pitch_table(layer, true))[index]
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
        // A waiting Off of its pitch ends its note when it lands, as plain events do, and so does
        // the Off of a tile tapped since the last step, a step after its On.
        let cut = self
            .pitch_of(layer, index)
            .is_some_and(|pitch| self.queued(slot, pitch) || self.tapped(layer, pitch));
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

    /// The slot a Keys layer's tiles sound on.
    pub(super) fn keys_slot(&self, layer: usize) -> usize {
        self.runner.layers[layer].link.activate.slot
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
            format!("t{}.{}.{}", hit.instrument_slot, hit.voice, hit.pad)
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
