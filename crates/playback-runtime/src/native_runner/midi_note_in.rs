//! Notes from a MIDI keyboard on channels 1-8 play instrument slots I1-I8 live, and every
//! overdubbing Looper linked to that slot records them as tile presses.

use super::drum_config::drum_voice_midi_note;
use super::held_keys::{KeyEvent, KeyPress, Sound};
use super::modulation::sampler::{holds_keys, note_off_cuts};
use super::modulation::RoutedMusicalEvents;
use super::{InstrumentType, NativeRunner, GRID_HEIGHT, GRID_WIDTH, INSTRUMENT_COUNT, LAYER_COUNT};
use crate::protocol::{RunnerMessage, TileHit};
use crate::runtime::MidiNote;
use platform_core::{NativeBehaviorState, StepPhase};
use realtime_engine::synth::SAMPLE_SLOTS_PER_INSTRUMENT;
use serde_json::Value;

/// A Sampler plays its slots 1-8 on notes 36-43, as the audio engine reads a plain note; other
/// notes play nothing.
const SAMPLER_FIRST_NOTE: u8 = 36;

/// A keyboard key still down, which its note-off, Stop, Panic or a patch load lets up.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct HeldKeyboardNote {
    slot: u8,
    note: u8,
    /// The sample pad a Drum key plays, so its key-up ends only that pad.
    pad: Option<u8>,
    /// The tile each layer's Looper recorded the press on.
    recorded_tiles: [Option<u8>; LAYER_COUNT],
}

impl NativeRunner {
    /// A note `PlaybackRuntime` recognized as the echo of one it sent never reaches here.
    pub(super) fn send_midi_note(&mut self, note: MidiNote) -> Result<Vec<RunnerMessage>, String> {
        let mut routed = RoutedMusicalEvents::default();
        let plays =
            self.midi.enabled && self.midi.notes_in && usize::from(note.channel) < INSTRUMENT_COUNT;
        // A key pressed while Notes In played still lets up after Notes In stops; a key-up of a
        // key Notes In never pressed, such as the echo of a note-off this runtime sent, releases
        // nothing.
        let was_down = self.let_up_keyboard_note(note.channel, note.note);
        if note.velocity > 0 && plays {
            self.play_keyboard_note(note, &mut routed);
        } else if let Some(pad) = was_down {
            routed.keys.push(KeyEvent::Release {
                slot: note.channel,
                pitch: note.note,
                pad,
                origin: None,
            });
        }
        self.drop_muted_midi_note_ons(&mut routed);
        self.sound_keys(&mut routed);
        let mut messages = Vec::with_capacity(4);
        if !routed.is_empty() {
            let now = self.display.transients.now();
            self.display.transients.trigger_event_dot(now);
            push_routed(&mut messages, routed);
        }
        messages.extend(self.messages_without_snapshot()?);
        Ok(messages)
    }

    /// Presses the key on its slot, untransposed: held until its key-up on a Hold slot or a MIDI
    /// Drum, otherwise played like a One-Shot Link note (its Gate, or the whole sample), its
    /// key-up following the slot's Note Off.
    fn play_keyboard_note(&mut self, note: MidiNote, routed: &mut RoutedMusicalEvents) {
        let slot = note.channel;
        let Some(instrument) = self.instruments.get(usize::from(slot)) else {
            return;
        };
        let kind = instrument.kind;
        let mut stamped_tile = None;
        let sound = match kind {
            InstrumentType::Synth | InstrumentType::Fm | InstrumentType::Pluck => {
                Some(Sound::Audio {
                    channel: slot,
                    note: note.note,
                    velocity: note.velocity,
                })
            }
            InstrumentType::Sampler => {
                let sample_slot = usize::from(note.note.wrapping_sub(SAMPLER_FIRST_NOTE));
                if sample_slot >= SAMPLE_SLOTS_PER_INSTRUMENT {
                    return;
                }
                stamped_tile = Some(lowest_stamp(
                    instrument.sample_assignments.iter().filter_map(|stamp| {
                        (stamp.sample_slot == sample_slot).then_some((stamp.x, stamp.y))
                    }),
                ));
                Some(Sound::Audio {
                    channel: slot,
                    note: note.note,
                    velocity: note.velocity,
                })
            }
            InstrumentType::Drum => {
                let Some(hit) = drum_hit_for_note(&instrument.drum_config, slot, note) else {
                    return;
                };
                stamped_tile = Some(lowest_drum_stamp(&instrument.drum_config, hit.voice));
                Some(Sound::Drum(hit))
            }
            InstrumentType::Midi | InstrumentType::MidiDrum => {
                let Some(channel) = instrument
                    .midi_output_channel()
                    .filter(|_| self.midi.notes_thru)
                else {
                    return;
                };
                if kind == InstrumentType::MidiDrum {
                    stamped_tile = Some(lowest_stamp(
                        instrument.midi_drum.assignments.iter().filter_map(|stamp| {
                            (stamp.note == note.note).then_some((stamp.x, stamp.y))
                        }),
                    ));
                }
                Some(Sound::Midi {
                    channel,
                    note: note.note,
                    velocity: note.velocity,
                })
            }
            InstrumentType::None => return,
        };
        // A MIDI Drum forwards the key as played; every other slot plays it as a Link note.
        let holds = kind == InstrumentType::MidiDrum || holds_keys(instrument);
        let cuts = holds || note_off_cuts(instrument);
        let length_ms = instrument.gate_length_ms(self.clock_bpm());
        let recorded_tiles = self.record_keyboard_press(slot, note.note, stamped_tile);
        let Some(sound) = sound else {
            return;
        };
        // A drum key records as a tap: the Looper has its press and release at once.
        let recorded_tiles = if kind == InstrumentType::Drum {
            self.record_keyboard_release(&recorded_tiles);
            [None; LAYER_COUNT]
        } else {
            recorded_tiles
        };
        self.keyboard_notes.push(HeldKeyboardNote {
            slot,
            note: note.note,
            pad: sound.pad(),
            recorded_tiles,
        });
        routed.keys.push(KeyEvent::Press(KeyPress {
            slot,
            pitch: note.note,
            sound,
            length_ms,
            holds,
            cuts,
            origin: None,
            let_go: false,
        }));
    }

    /// The keyboard keys down, as (slot, note).
    #[cfg(test)]
    pub(super) fn keyboard_keys(&self) -> Vec<(u8, u8)> {
        self.keyboard_notes
            .iter()
            .map(|held| (held.slot, held.note))
            .collect()
    }

    /// Lets up the keyboard key `slot` and `note` if it is down, returning the pad it played:
    /// each Looper that recorded its press records the release.
    fn let_up_keyboard_note(&mut self, slot: u8, note: u8) -> Option<Option<u8>> {
        let index = self
            .keyboard_notes
            .iter()
            .position(|held| held.slot == slot && held.note == note)?;
        let held = self.keyboard_notes.swap_remove(index);
        self.record_keyboard_release(&held.recorded_tiles);
        Some(held.pad)
    }

    /// Releases every keyboard key still down, as Notes In turning off does, or with
    /// `forwarded_only` just the keys forwarded to a MIDI slot, as Notes Thru turning off does.
    pub(super) fn release_keyboard_notes(&mut self, forwarded_only: bool) {
        let mut released = RoutedMusicalEvents::default();
        let (letting_up, kept): (Vec<_>, Vec<_>) = std::mem::take(&mut self.keyboard_notes)
            .into_iter()
            .partition(|held| {
                !forwarded_only
                    || self
                        .instruments
                        .get(usize::from(held.slot))
                        .is_some_and(|instrument| instrument.kind.is_midi())
            });
        self.keyboard_notes = kept;
        for held in letting_up {
            released.keys.push(KeyEvent::Release {
                slot: held.slot,
                pitch: held.note,
                pad: held.pad,
                origin: None,
            });
            self.record_keyboard_release(&held.recorded_tiles);
        }
        self.sound_keys(&mut released);
        self.transpose.pending_note_offs.extend(released);
    }

    /// Records the release of every keyboard key still down on `layer`'s Looper as it punches
    /// out, as it does for its grid keys, so no recorded press plays on pass after pass; the
    /// key-up then records nothing more.
    pub(super) fn record_keyboard_releases_on_punch_out(&mut self, layer: usize) {
        let phase = self.layer_step_phase(layer);
        let Some(engine) = self.layers.get_mut(layer).map(|layer| &mut layer.engine) else {
            return;
        };
        let mut changed = false;
        for held in &mut self.keyboard_notes {
            if let Some(tile) = held.recorded_tiles.get_mut(layer).and_then(Option::take) {
                changed |= engine.record_outside_tile(usize::from(tile), false, phase);
            }
        }
        if changed {
            self.mark_fast_autosave_dirty();
        }
    }

    /// Lets every keyboard key on a slot in the `slots` bit mask up without a release of its
    /// own, after a drain released their keys, so a later key-up ends nothing.
    pub(super) fn forget_keyboard_notes(&mut self, slots: u16) {
        let (forgotten, kept) = std::mem::take(&mut self.keyboard_notes)
            .into_iter()
            .partition(|held| slots & 1_u16.checked_shl(u32::from(held.slot)).unwrap_or(0) != 0);
        self.keyboard_notes = kept;
        for held in forgotten {
            self.record_keyboard_release(&held.recorded_tiles);
        }
    }

    /// A Drum, Sampler or MIDI Drum slot records on its lowest tile stamped with what the key played
    /// (`stamped_tile`); the other slots on the tile each Looper's mapping plays as the note
    /// under the Play Transpose that layer plays with.
    fn record_keyboard_press(
        &mut self,
        slot: u8,
        note: u8,
        stamped_tile: Option<Option<usize>>,
    ) -> [Option<u8>; LAYER_COUNT] {
        let offsets: [i8; LAYER_COUNT] =
            std::array::from_fn(|layer| self.play_transpose_offset_for_layer(layer));
        let phases: [StepPhase; LAYER_COUNT] =
            std::array::from_fn(|layer| self.layer_step_phase(layer));
        // Another layer's overdubbing Looper takes its Link at its own steps; a note it records
        // takes it now, as a press on it does.
        let links: [Option<_>; LAYER_COUNT] = std::array::from_fn(|layer| {
            let overdubbing = self.layers.get(layer).is_some_and(|other| {
                matches!(other.engine.state(), NativeBehaviorState::Looper(looper)
                    if looper.mode.as_str() == "overdub")
            });
            (overdubbing && layer != self.active_layer_index).then(|| {
                (
                    self.interpretation_profile_for_layer(layer),
                    self.mapping_config_for_layer(layer),
                )
            })
        });
        let mut recorded = [None; LAYER_COUNT];
        for ((layer_index, layer), link) in self.layers.iter_mut().enumerate().zip(links) {
            if let Some((profile, mapping)) = link {
                layer.engine.set_interpretation_profile(profile);
                layer.engine.set_mapping_config(mapping);
            }
            if !layer.engine.records_outside_notes_for(slot) {
                continue;
            }
            let offset = offsets[layer_index];
            let Ok(mapped_note) = u8::try_from(i16::from(note) - i16::from(offset)) else {
                continue;
            };
            let Some(tile) =
                stamped_tile.unwrap_or_else(|| layer.engine.tile_for_note(mapped_note))
            else {
                continue;
            };
            if layer
                .engine
                .record_outside_tile(tile, true, phases[layer_index])
            {
                recorded[layer_index] = u8::try_from(tile).ok();
            }
        }
        if recorded.iter().any(Option::is_some) {
            self.mark_fast_autosave_dirty();
        }
        recorded
    }

    fn record_keyboard_release(&mut self, recorded_tiles: &[Option<u8>; LAYER_COUNT]) {
        let phases: [StepPhase; LAYER_COUNT] =
            std::array::from_fn(|layer| self.layer_step_phase(layer));
        let mut changed = false;
        for ((layer, tile), phase) in self.layers.iter_mut().zip(recorded_tiles).zip(phases) {
            if let Some(tile) = tile {
                changed |= layer
                    .engine
                    .record_outside_tile(usize::from(*tile), false, phase);
            }
        }
        if changed {
            self.mark_fast_autosave_dirty();
        }
    }
}

/// A Drum slot plays the voice whose Sound has this General MIDI note, as Send MIDI copies
/// its hits.
fn drum_hit_for_note(drum_config: &Value, slot: u8, note: MidiNote) -> Option<TileHit> {
    let voice = (0..8).find(|voice| drum_voice_midi_note(drum_config, *voice) == note.note)?;
    Some(TileHit {
        instrument_slot: slot,
        voice,
        tile: 0,
        pitch_cents: 0,
        velocity: note.velocity,
        midi_note: note.note,
    })
}

fn lowest_drum_stamp(drum_config: &Value, voice: u8) -> Option<usize> {
    let stamps = drum_config.get("assignments").and_then(Value::as_array)?;
    lowest_stamp(stamps.iter().filter_map(|stamp| {
        (stamp.get("voice").and_then(Value::as_u64) == Some(u64::from(voice))).then_some((
            usize::try_from(stamp.get("x")?.as_u64()?).ok()?,
            usize::try_from(stamp.get("y")?.as_u64()?).ok()?,
        ))
    }))
}

fn lowest_stamp(tiles: impl Iterator<Item = (usize, usize)>) -> Option<usize> {
    tiles
        .filter(|&(x, y)| x < GRID_WIDTH && y < GRID_HEIGHT)
        .map(|(x, y)| y * GRID_WIDTH + x)
        .min()
}

fn push_routed(messages: &mut Vec<RunnerMessage>, routed: RoutedMusicalEvents) {
    if !routed.audio.is_empty() {
        messages.push(RunnerMessage::MusicalEvents {
            events: routed.audio,
        });
    }
    if !routed.midi.is_empty() {
        messages.push(RunnerMessage::MidiEvents {
            events: routed.midi,
        });
    }
    if !routed.tiles.is_empty() {
        messages.push(RunnerMessage::TileHits { hits: routed.tiles });
    }
}
