//! What a slot sounds for a key of a MIDI keyboard: a pitched slot its note, a Sampler a sample
//! slot, a Drum the voice of that General MIDI note, a MIDI slot its own channel, with the tile a
//! Looper records a Drum, Sampler or MIDI Drum key on. A Sampler or Drum key with a tile plays
//! as that tile's pad: its Tune and Level, and Follow Transp.

use super::drum_config::drum_voice_midi_note;
use super::held_keys::Sound;
use super::modulation::tile_routing::{drum_hit_for_intent, sampler_hit_for_intent};
use super::{InstrumentType, NativeInstrumentSlot, GRID_HEIGHT, GRID_WIDTH};
use crate::protocol::TileHit;
use crate::runtime::MidiNote;
use platform_core::{TileTriggerIntent, TileTriggerKind};
use realtime_engine::synth::SAMPLE_SLOTS_PER_INSTRUMENT;
use serde_json::Value;

/// A Sampler plays its slots 1-8 on notes 36-43, as the audio engine reads a plain note; other
/// notes play nothing.
const SAMPLER_FIRST_NOTE: u8 = 36;

/// What slot `slot` of `instruments` sounds for a keyboard `note` moved by `offset`, with, on a
/// Drum, Sampler or MIDI Drum, the lowest tile stamped with it, if any; None when it plays nothing
/// for the note. A pitched note moves by `offset`, a pad by it under Follow Transp.; a MIDI slot
/// sounds only with Notes Thru on.
pub(super) fn keyboard_sound(
    instruments: &[NativeInstrumentSlot],
    slot: u8,
    note: MidiNote,
    offset: i8,
    notes_thru: bool,
) -> Option<(Sound, Option<Option<usize>>)> {
    let instrument = instruments.get(usize::from(slot))?;
    let moved = (i16::from(note.note) + i16::from(offset)).clamp(0, 127) as u8;
    match instrument.kind {
        InstrumentType::Synth | InstrumentType::Fm | InstrumentType::Pluck => Some((
            Sound::Audio {
                channel: slot,
                note: moved,
                velocity: note.velocity,
            },
            None,
        )),
        InstrumentType::Sampler => {
            let sample_slot = usize::from(note.note.wrapping_sub(SAMPLER_FIRST_NOTE));
            (sample_slot < SAMPLE_SLOTS_PER_INSTRUMENT).then(|| {
                let stamped =
                    lowest_stamp(instrument.sample_assignments.iter().filter_map(|stamp| {
                        (stamp.sample_slot == sample_slot).then_some((stamp.x, stamp.y))
                    }));
                let pad = stamped.and_then(|tile| {
                    sampler_hit_for_intent(
                        instrument,
                        slot,
                        &pad_at(tile),
                        note.velocity,
                        offset,
                        None,
                    )
                });
                let sound = pad.map_or(
                    Sound::Audio {
                        channel: slot,
                        note: note.note,
                        velocity: note.velocity,
                    },
                    Sound::Sample,
                );
                (sound, Some(stamped))
            })
        }
        InstrumentType::Drum => {
            let hit = drum_hit_for_note(&instrument.drum_config, slot, note)?;
            let stamped = lowest_drum_stamp(&instrument.drum_config, hit.voice);
            let pad = stamped.and_then(|tile| {
                drum_hit_for_intent(
                    instruments,
                    slot,
                    &pad_at(tile),
                    note.velocity,
                    offset,
                    None,
                )
            });
            Some((Sound::Drum(pad.unwrap_or(hit)), Some(stamped)))
        }
        InstrumentType::Midi | InstrumentType::MidiDrum => {
            let channel = instrument.midi_output_channel().filter(|_| notes_thru)?;
            let drum = instrument.kind == InstrumentType::MidiDrum;
            let stamped =
                drum.then(|| {
                    lowest_stamp(instrument.midi_drum.assignments.iter().filter_map(|stamp| {
                        (stamp.note == note.note).then_some((stamp.x, stamp.y))
                    }))
                });
            let sound = Sound::Midi {
                channel,
                note: if drum { note.note } else { moved },
                velocity: note.velocity,
            };
            Some((sound, stamped))
        }
        InstrumentType::None => None,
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

/// A press on tile `tile`, as a finger on its pad.
fn pad_at(tile: usize) -> TileTriggerIntent {
    TileTriggerIntent {
        x: tile % GRID_WIDTH,
        y: tile / GRID_WIDTH,
        kind: TileTriggerKind::Activate,
        degree: 0,
        intensity: platform_core::DEFAULT_TILE_INTENSITY,
    }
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
