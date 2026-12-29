//! What a pad of a Sampler or Drum plays when it is hit: its sample slot or kit voice, with the
//! Tune and Level stamped on it.

use super::drum_config::drum_voice_midi_note;
use super::instrument_runtime::BASE_TRIGGER_VELOCITY;
use super::pad::Pad;
use super::pad_assignment::NativePadAssignment;
use super::NativeInstrumentSlot;
use crate::protocol::PadHit;
use realtime_engine::synth::{PAD_PITCH_CENTS_LIMIT, SAMPLER_FIRST_NOTE};

/// A hit on `pad` of the Drum on `slot`; None when no voice is assigned to it.
pub(super) fn drum_pad_hit(
    instrument: &NativeInstrumentSlot,
    slot: u8,
    pad: Pad,
    velocity: u8,
    transpose_offset: i8,
    link_note: Option<u8>,
) -> Option<PadHit> {
    let assignment = pad_assignment(instrument, pad)?;
    let pads = &instrument.drum_pads;
    let voice = assignment.voice as u8;
    Some(PadHit {
        instrument_slot: slot,
        voice,
        pad: pad.index() as u8,
        pitch_cents: pad_pitch_cents(
            assignment.tune_semis,
            assignment.tune_cents,
            pads.follow_transpose.then_some(transpose_offset),
            link_note.filter(|_| pads.follow_pitch),
        ),
        velocity: scale_velocity(pads.pad_velocity(assignment.level.as_deref()), velocity),
        length_ms: None,
        midi_note: drum_voice_midi_note(&instrument.drum_config, voice),
    })
}

/// A hit on `pad` of the Sampler on `slot`; None when no sample slot is assigned to it.
pub(super) fn sampler_pad_hit(
    instrument: &NativeInstrumentSlot,
    slot: u8,
    pad: Pad,
    velocity: u8,
    transpose_offset: i8,
    link_note: Option<u8>,
) -> Option<PadHit> {
    let assignment = pad_assignment(instrument, pad)?;
    Some(PadHit {
        instrument_slot: slot,
        voice: assignment.voice as u8,
        pad: pad.index() as u8,
        pitch_cents: pad_pitch_cents(
            assignment.tune_semis,
            assignment.tune_cents,
            instrument
                .sample_follow_transpose
                .then_some(transpose_offset),
            link_note.filter(|_| instrument.sample_follow_pitch),
        ),
        velocity: sampler_pad_velocity(velocity, assignment, instrument),
        length_ms: None,
        midi_note: SAMPLER_FIRST_NOTE + assignment.voice as u8,
    })
}

/// What Assign put on `pad` of a Drum or Sampler, if anything.
pub(super) fn pad_assignment(
    instrument: &NativeInstrumentSlot,
    pad: Pad,
) -> Option<&NativePadAssignment> {
    instrument
        .pad_assignments()
        .iter()
        .find(|assignment| assignment.pad == pad)
}

pub(super) fn sampler_pad_velocity(
    source_velocity: u8,
    assignment: &NativePadAssignment,
    instrument: &NativeInstrumentSlot,
) -> u8 {
    let level = assignment
        .level
        .as_deref()
        .filter(|_| instrument.sample_velocity_levels_enabled);
    let base: u8 = match level {
        Some("high") => instrument.sample_velocity_high,
        Some("medium") => instrument.sample_velocity_medium,
        Some("low") => instrument.sample_velocity_low,
        _ => instrument.sample_base_velocity,
    };
    scale_velocity(base, source_velocity)
}

/// Link notes play relative to C4 (MIDI 60), so a pad's stamped tune sets which pitch its
/// sample sounds at C4.
pub(super) const FOLLOW_PITCH_CENTER_NOTE: u8 = 60;

fn pad_pitch_cents(
    tune_semis: i8,
    tune_cents: i8,
    transpose: Option<i8>,
    link_note: Option<u8>,
) -> i16 {
    let semitones = i16::from(tune_semis)
        + transpose.map_or(0, i16::from)
        + link_note.map_or(0, |note| {
            i16::from(note) - i16::from(FOLLOW_PITCH_CENTER_NOTE)
        });
    (semitones * 100 + i16::from(tune_cents)).clamp(-PAD_PITCH_CENTS_LIMIT, PAD_PITCH_CENTS_LIMIT)
}

/// A MIDI slot's own velocity `base` as a trigger at `velocity` plays it: the base velocity
/// sends `base` itself, the tile's intensity or X/Y Velocity above or below it in proportion.
pub(super) fn velocity_against_base(base: u8, velocity: u8) -> u8 {
    (u16::from(base) * u16::from(velocity.clamp(1, 127)) / u16::from(BASE_TRIGGER_VELOCITY))
        .clamp(1, 127) as u8
}

fn scale_velocity(level_velocity: u8, source_velocity: u8) -> u8 {
    (((u16::from(level_velocity) * u16::from(source_velocity.clamp(1, 127))) / 127).clamp(1, 127))
        as u8
}
