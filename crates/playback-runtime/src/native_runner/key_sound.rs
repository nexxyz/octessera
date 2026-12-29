//! What a pressed key sounds as on its instrument, as the instrument is now: Synth, FM, Plucked
//! and MIDI Inst. play its note, Sampler, Drum and MIDI Drum its pad.

use super::held_keys::{KeyPress, KeyRelease, Sound};
use super::pad_hits::{drum_pad_hit, pad_assignment, sampler_pad_hit, velocity_against_base};
use super::{InstrumentType, NativeInstrumentSlot};
use platform_core::MusicalEvent;

/// What `press` sounds as; None when its instrument plays nothing for it: an unassigned pad, a
/// Drum or MIDI Drum key with no pad, or an Off MIDI Inst. or MIDI Drum. A Sampler plays a key
/// with no pad as the sample slot its note names.
pub(super) fn sound_of(instruments: &[NativeInstrumentSlot], press: &KeyPress) -> Option<Sound> {
    let KeyPress {
        slot,
        note,
        pad,
        velocity,
        transpose,
        ..
    } = *press;
    let as_played = Sound::Audio {
        channel: slot,
        note,
        velocity,
    };
    let Some(instrument) = instruments.get(usize::from(slot)) else {
        return pad.is_none().then_some(as_played);
    };
    let transposed = (i16::from(note) + i16::from(transpose)).clamp(0, 127) as u8;
    let mut sound = match instrument.kind {
        InstrumentType::Synth | InstrumentType::Fm | InstrumentType::Pluck => Sound::Audio {
            channel: slot,
            note: transposed,
            velocity,
        },
        InstrumentType::Midi => Sound::Midi {
            channel: instrument.midi_output_channel()?,
            note: transposed,
            velocity: velocity_against_base(instrument.midi_velocity, velocity),
        },
        InstrumentType::MidiDrum => match instrument.midi_drum_note_on(pad?)? {
            MusicalEvent::NoteOn {
                channel,
                note,
                velocity: pad_velocity,
                ..
            } => Sound::Midi {
                channel,
                note,
                velocity: velocity_against_base(pad_velocity, velocity),
            },
            _ => return None,
        },
        InstrumentType::Drum => {
            let hit = drum_pad_hit(instrument, slot, pad?, velocity, transpose, Some(note));
            Sound::Drum(hit?)
        }
        InstrumentType::Sampler => match pad {
            Some(pad) => {
                let hit = sampler_pad_hit(instrument, slot, pad, velocity, transpose, Some(note));
                Sound::Sample(hit?)
            }
            None => as_played,
        },
        InstrumentType::None => as_played,
    };
    sound.shape_velocity(instrument.velocity_shape);
    Some(sound)
}

/// The voice `release` lets go of: on a Drum or Sampler the one assigned to its pad, or none at
/// all (the outer None) on an unassigned pad; every voice of its key on other slots and with no
/// pad.
pub(super) fn released_voice(
    instruments: &[NativeInstrumentSlot],
    release: &KeyRelease,
) -> Option<Option<u8>> {
    match (instruments.get(usize::from(release.slot)), release.pad) {
        (Some(slot), Some(pad))
            if matches!(slot.kind, InstrumentType::Drum | InstrumentType::Sampler) =>
        {
            pad_assignment(slot, pad).map(|assignment| Some(assignment.voice as u8))
        }
        _ => Some(None),
    }
}
