//! The pads of a Sampler, Drum or MIDI Drum that play a MIDI keyboard's key: those set to its
//! sample slot, to the voice of that General MIDI note, or to its note.

use super::drum_config::drum_voice_midi_note;
use super::pad::Pad;
use super::{InstrumentType, NativeInstrumentSlot};
use realtime_engine::synth::{SAMPLER_FIRST_NOTE, SAMPLE_SLOTS_PER_INSTRUMENT};
use serde_json::Value;

/// The Drum voice whose Sound has this General MIDI note, as Send MIDI copies its hits.
fn drum_voice_for_note(drum_config: &Value, note: u8) -> Option<u8> {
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
/// slot, voice or note. None on an instrument that plays notes.
pub(super) fn pads_for_key(
    instrument: &NativeInstrumentSlot,
    note: u8,
) -> Option<impl Iterator<Item = Pad> + '_> {
    if !instrument.kind.plays_pads() {
        return None;
    }
    let voice = voice_for_key(instrument, note);
    let voiced = instrument.pad_assignments().iter();
    let voiced = voiced.filter(move |assigned| Some(assigned.voice) == voice);
    let notes = match instrument.kind {
        InstrumentType::MidiDrum => &instrument.midi_drum.assignments[..],
        _ => &[],
    };
    let noted = notes.iter().filter(move |assigned| assigned.note == note);
    let pads = voiced.map(|assigned| assigned.pad);
    Some(pads.chain(noted.map(|assigned| assigned.pad)))
}
