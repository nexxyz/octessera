//! What a slot sounds for a key of a MIDI keyboard: a pitched slot its note, a Sampler a sample
//! slot, a Drum the voice of that General MIDI note, a MIDI slot its own channel; and the pad
//! a Drum, Sampler or MIDI Drum key plays. A Sampler or Drum key with a pad plays as that pad: its
//! Tune and Level, Follow Transp., and an Arp turn's steps off its note under Follow Pitch.

use super::drum_config::drum_voice_midi_note;
use super::held_keys::{KeyPress, Sound};
use super::key_sound::shifted;
use super::pad::Pad;
use super::pad_hits::{drum_pad_hit, sampler_pad_hit, FOLLOW_PITCH_CENTER_NOTE};
use super::{InstrumentType, NativeInstrumentSlot, NativeLinkLayer};
use crate::protocol::PadHit;
use realtime_engine::synth::{SAMPLER_FIRST_NOTE, SAMPLE_SLOTS_PER_INSTRUMENT};
use serde_json::Value;

/// The pad a keyboard's `note` plays on `instrument` under `link`, if any, on a Drum, Sampler or
/// MIDI Drum; the outer None when the slot plays nothing for the note. A MIDI slot sounds only with
/// Notes Thru on.
pub(super) fn keyboard_pad(
    instrument: &NativeInstrumentSlot,
    note: u8,
    notes_thru: bool,
    link: &NativeLinkLayer,
) -> Option<Option<Option<Pad>>> {
    match instrument.kind {
        InstrumentType::Synth | InstrumentType::Fm | InstrumentType::Pluck => Some(None),
        InstrumentType::Sampler | InstrumentType::Drum => {
            voice_for_key(instrument, note)?;
            Some(Some(played_pad(pads_for_key(instrument, note), link)))
        }
        InstrumentType::Midi | InstrumentType::MidiDrum => {
            instrument.midi_output_channel().filter(|_| notes_thru)?;
            Some(
                (instrument.kind == InstrumentType::MidiDrum)
                    .then(|| played_pad(pads_for_key(instrument, note), link)),
            )
        }
        InstrumentType::None => None,
    }
}

/// What `press`, a keyboard's key, sounds as on `instrument`, before its Vel Curve and Vel Scale;
/// None when it plays nothing for it. A pitched note moves by the press's transpose and an Arp turn's
/// shift, a pad by them under Follow Transp. and Follow Pitch.
pub(super) fn keyboard_sound(instrument: &NativeInstrumentSlot, press: &KeyPress) -> Option<Sound> {
    let KeyPress {
        slot,
        note,
        pad,
        velocity,
        transpose,
        shift,
        ..
    } = *press;
    // The key names the pad, so its note asks for no pitch but an Arp turn's shift.
    let link_note = Some(shifted(FOLLOW_PITCH_CENTER_NOTE, shift));
    let audio = |note| Sound::Audio {
        channel: slot,
        note,
        velocity,
    };
    Some(match instrument.kind {
        InstrumentType::Synth | InstrumentType::Fm | InstrumentType::Pluck => {
            audio(press.transposed_note())
        }
        InstrumentType::Sampler => pad
            .and_then(|pad| sampler_pad_hit(instrument, slot, pad, velocity, transpose, link_note))
            .map_or(audio(note), Sound::Sample),
        InstrumentType::Drum => {
            let pad_hit = pad.and_then(|pad| {
                drum_pad_hit(instrument, slot, pad, velocity, transpose, link_note)
            });
            Sound::Drum(match pad_hit {
                Some(hit) => hit,
                None => PadHit {
                    instrument_slot: slot,
                    voice: drum_voice_for_note(&instrument.drum_config, note)?,
                    pad: 0,
                    pitch_cents: 0,
                    velocity,
                    length_ms: None,
                    midi_note: note,
                },
            })
        }
        InstrumentType::Midi => Sound::Midi {
            channel: instrument.midi_output_channel()?,
            note: press.transposed_note(),
            velocity,
        },
        InstrumentType::MidiDrum => Sound::Midi {
            channel: instrument.midi_output_channel()?,
            note,
            velocity,
        },
        InstrumentType::None => return None,
    })
}

/// The Drum voice whose Sound has this General MIDI note, as Send MIDI copies its hits.
pub(super) fn drum_voice_for_note(drum_config: &Value, note: u8) -> Option<u8> {
    (0..8).find(|voice| drum_voice_midi_note(drum_config, *voice) == note)
}

/// The sample slot of a Sampler or the voice of a Drum that a key at `note` plays.
fn voice_for_key(instrument: &NativeInstrumentSlot, note: u8) -> Option<usize> {
    match instrument.kind {
        InstrumentType::Sampler => Some(usize::from(note.wrapping_sub(SAMPLER_FIRST_NOTE)))
            .filter(|slot| *slot < SAMPLE_SLOTS_PER_INSTRUMENT),
        InstrumentType::Drum => drum_voice_for_note(&instrument.drum_config, note).map(usize::from),
        _ => None,
    }
}

/// The pads of a Sampler, Drum or MIDI Drum that play a key at `note`: those set to its sample
/// slot, voice or note.
pub(super) fn pads_for_key(
    instrument: &NativeInstrumentSlot,
    note: u8,
) -> impl Iterator<Item = Pad> + '_ {
    let voice = voice_for_key(instrument, note);
    let voiced = instrument.pad_assignments().iter();
    let voiced = voiced.filter(move |assigned| Some(assigned.voice) == voice);
    let notes = match instrument.kind {
        InstrumentType::MidiDrum => &instrument.midi_drum.assignments[..],
        _ => &[],
    };
    let noted = notes.iter().filter(move |assigned| assigned.note == note);
    voiced
        .map(|assigned| assigned.pad)
        .chain(noted.map(|assigned| assigned.pad))
}

/// The lowest of `pads` whose own tile plays it, else the lowest.
fn played_pad(pads: impl Iterator<Item = Pad>, link: &NativeLinkLayer) -> Option<Pad> {
    pads.min_by_key(|pad| (link.mapping_tile(pad.tile()) != pad.tile(), *pad))
}
