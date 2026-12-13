use super::super::super::drum_config::{
    drum_base_velocity, drum_velocity_level, drum_velocity_levels_enabled, drum_voice_midi_note,
};
use super::super::super::sample_assignment_payload::tile_offset;
use super::super::super::{NativeInstrumentSlot, NativeSampleAssignment, GRID_WIDTH};
use crate::native_runner::instrument_runtime::BASE_TRIGGER_VELOCITY;
use crate::native_runner::InstrumentType;
use crate::protocol::TileHit;
use platform_core::TileTriggerIntent;
use realtime_engine::synth::TILE_PITCH_CENTS_LIMIT;
use serde_json::Value;

/// Sampler slots 1..8 copy to MIDI out as C1..G1 (36..43) under Send MIDI: all inst.
const SAMPLER_FIRST_MIDI_NOTE: u8 = 36;

pub(in crate::native_runner) fn tile_index(x: usize, y: usize) -> u8 {
    (y * GRID_WIDTH + x) as u8
}

pub(in crate::native_runner) fn drum_hit_for_intent(
    instruments: &[NativeInstrumentSlot],
    slot: u8,
    intent: &TileTriggerIntent,
    velocity: u8,
    transpose_offset: i8,
    link_note: Option<u8>,
) -> Option<TileHit> {
    let instrument = instruments.get(slot as usize)?;
    if instrument.kind != InstrumentType::Drum {
        return None;
    }
    let assignment = instrument
        .drum_config
        .get("assignments")?
        .as_array()?
        .iter()
        .find(|tile| {
            tile.get("x").and_then(Value::as_u64) == Some(intent.x as u64)
                && tile.get("y").and_then(Value::as_u64) == Some(intent.y as u64)
        })?;
    let voice = u8::try_from(assignment.get("voice")?.as_u64()?).ok()?;
    if voice > 7 {
        return None;
    }
    let tune_semis = tile_offset(assignment, "tuneSemis", 24);
    let tune_cents = tile_offset(assignment, "tuneCents", 100);
    let level = assignment.get("level").and_then(Value::as_str);
    let flag = |key: &str| {
        instrument
            .drum_config
            .get(key)
            .and_then(Value::as_bool)
            .unwrap_or(false)
    };
    Some(TileHit {
        instrument_slot: slot,
        voice,
        tile: tile_index(intent.x, intent.y),
        pitch_cents: tile_pitch_cents(
            tune_semis,
            tune_cents,
            flag("followTranspose").then_some(transpose_offset),
            link_note.filter(|_| flag("followPitch")),
        ),
        velocity: scale_velocity(
            level
                .filter(|_| drum_velocity_levels_enabled(&instrument.drum_config))
                .and_then(|level| drum_velocity_level(&instrument.drum_config, level))
                .unwrap_or_else(|| drum_base_velocity(&instrument.drum_config)),
            velocity,
        ),
        midi_note: drum_voice_midi_note(&instrument.drum_config, voice),
    })
}

pub(in crate::native_runner) fn sampler_hit_for_intent(
    instrument: &NativeInstrumentSlot,
    slot: u8,
    intent: &TileTriggerIntent,
    velocity: u8,
    transpose_offset: i8,
    link_note: Option<u8>,
) -> Option<TileHit> {
    let assignment = sampler_assignment_at(instrument, intent)?;
    Some(TileHit {
        instrument_slot: slot,
        voice: assignment.sample_slot.min(7) as u8,
        tile: tile_index(intent.x, intent.y),
        pitch_cents: tile_pitch_cents(
            assignment.tune_semis,
            assignment.tune_cents,
            instrument
                .sample_follow_transpose
                .then_some(transpose_offset),
            link_note.filter(|_| instrument.sample_follow_pitch),
        ),
        velocity: super::sampler_assignment_velocity(velocity, assignment, instrument),
        midi_note: SAMPLER_FIRST_MIDI_NOTE + assignment.sample_slot.min(7) as u8,
    })
}

pub(in crate::native_runner) fn tile_release(slot: u8, voice: u8, tile: u8) -> TileHit {
    TileHit {
        instrument_slot: slot,
        voice,
        tile,
        pitch_cents: 0,
        velocity: 0,
        midi_note: 0,
    }
}

fn sampler_assignment_at<'a>(
    instrument: &'a NativeInstrumentSlot,
    intent: &TileTriggerIntent,
) -> Option<&'a NativeSampleAssignment> {
    instrument
        .sample_assignments
        .iter()
        .find(|assignment| assignment.x == intent.x && assignment.y == intent.y)
}

/// Link notes play relative to C4 (MIDI 60), so a tile's stamped tune sets which pitch its
/// sample sounds at C4.
const FOLLOW_PITCH_CENTER_NOTE: i16 = 60;

fn tile_pitch_cents(
    tune_semis: i8,
    tune_cents: i8,
    transpose: Option<i8>,
    link_note: Option<u8>,
) -> i16 {
    let semitones = i16::from(tune_semis)
        + transpose.map_or(0, i16::from)
        + link_note.map_or(0, |note| i16::from(note) - FOLLOW_PITCH_CENTER_NOTE);
    (semitones * 100 + i16::from(tune_cents)).clamp(-TILE_PITCH_CENTS_LIMIT, TILE_PITCH_CENTS_LIMIT)
}

/// A MIDI slot's own velocity `base` as a trigger at `velocity` plays it: the base velocity
/// sends `base` itself, a stamp level or X/Y Velocity above or below it in proportion.
pub(in crate::native_runner) fn velocity_against_base(base: u8, velocity: u8) -> u8 {
    (u16::from(base) * u16::from(velocity.clamp(1, 127)) / u16::from(BASE_TRIGGER_VELOCITY))
        .clamp(1, 127) as u8
}

pub(in crate::native_runner) fn scale_velocity(level_velocity: u8, source_velocity: u8) -> u8 {
    (((u16::from(level_velocity) * u16::from(source_velocity.clamp(1, 127))) / 127).clamp(1, 127))
        as u8
}
