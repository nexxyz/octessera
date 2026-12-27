//! What a slot sounds for a key of a MIDI keyboard: a pitched slot its note, a Sampler a sample
//! slot, a Drum the voice of that General MIDI note, a MIDI slot its own channel, with the pad
//! a Drum, Sampler or MIDI Drum key plays. A Sampler or Drum key with a pad plays as that pad: its
//! Tune and Level, and Follow Transp.

use super::drum_config::drum_voice_midi_note;
use super::held_keys::Sound;
use super::pad::Pad;
use super::pad_hits::{drum_pad_hit, sampler_pad_hit};
use super::{InstrumentType, NativeInstrumentSlot, NativeLinkLayer};
use crate::protocol::PadHit;
use crate::runtime::MidiNote;
use realtime_engine::synth::{SAMPLER_FIRST_NOTE, SAMPLE_SLOTS_PER_INSTRUMENT};
use serde_json::Value;

/// What slot `slot` of `instruments` sounds for a keyboard `note` moved by `offset`, with, on a
/// Drum, Sampler or MIDI Drum, the pad it plays under `link`, if any; None when it plays nothing
/// for the note. The slot's Vel Curve and Vel Scale shape its velocity. A pitched note moves by
/// `offset`, a pad by it under Follow Transp.; a MIDI slot sounds only with Notes Thru on.
pub(super) fn keyboard_sound(
    instruments: &[NativeInstrumentSlot],
    slot: u8,
    note: MidiNote,
    offset: i8,
    notes_thru: bool,
    link: &NativeLinkLayer,
) -> Option<(Sound, Option<Option<Pad>>)> {
    let instrument = instruments.get(usize::from(slot))?;
    let moved = (i16::from(note.note) + i16::from(offset)).clamp(0, 127) as u8;
    let mut played = match instrument.kind {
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
                let pad = assigned_pad(instrument, sample_slot, link);
                let hit = pad.and_then(|pad| {
                    sampler_pad_hit(instrument, slot, pad, note.velocity, offset, None)
                });
                let sound = hit.map_or(
                    Sound::Audio {
                        channel: slot,
                        note: note.note,
                        velocity: note.velocity,
                    },
                    Sound::Sample,
                );
                (sound, Some(pad))
            })
        }
        InstrumentType::Drum => {
            let hit = drum_hit_for_note(&instrument.drum_config, slot, note)?;
            let pad = assigned_pad(instrument, usize::from(hit.voice), link);
            let pad_hit = pad
                .and_then(|pad| drum_pad_hit(instrument, slot, pad, note.velocity, offset, None));
            Some((Sound::Drum(pad_hit.unwrap_or(hit)), Some(pad)))
        }
        InstrumentType::Midi | InstrumentType::MidiDrum => {
            let channel = instrument.midi_output_channel().filter(|_| notes_thru)?;
            let drum = instrument.kind == InstrumentType::MidiDrum;
            let pad = drum.then(|| {
                let pads = instrument.midi_drum.assignments.iter();
                let pads = pads.filter(|assigned| assigned.note == note.note);
                played_pad(pads.map(|assigned| assigned.pad), link)
            });
            let sound = Sound::Midi {
                channel,
                note: if drum { note.note } else { moved },
                velocity: note.velocity,
            };
            Some((sound, pad))
        }
        InstrumentType::None => None,
    };
    if let Some((sound, _)) = &mut played {
        sound.shape_velocity(instrument.velocity_shape);
    }
    played
}

/// A Drum slot plays the voice whose Sound has this General MIDI note, as Send MIDI copies
/// its hits.
fn drum_hit_for_note(drum_config: &Value, slot: u8, note: MidiNote) -> Option<PadHit> {
    let voice = (0..8).find(|voice| drum_voice_midi_note(drum_config, *voice) == note.note)?;
    Some(PadHit {
        instrument_slot: slot,
        voice,
        pad: 0,
        pitch_cents: 0,
        velocity: note.velocity,
        midi_note: note.note,
    })
}

fn assigned_pad(
    instrument: &NativeInstrumentSlot,
    voice: usize,
    link: &NativeLinkLayer,
) -> Option<Pad> {
    let pads = instrument.pad_assignments().iter();
    let pads = pads.filter(|assignment| assignment.voice == voice);
    played_pad(pads.map(|assignment| assignment.pad), link)
}

/// The lowest of `pads` whose own tile plays it, else the lowest.
fn played_pad(pads: impl Iterator<Item = Pad>, link: &NativeLinkLayer) -> Option<Pad> {
    pads.min_by_key(|pad| (link.mapping_tile(pad.tile()) != pad.tile(), *pad))
}
