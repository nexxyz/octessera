//! The voice and tile fields that instruments, drum kits and layers check alike: amp, envelopes and
//! filter, one-level voice rows, note gate, velocity levels and a tile's level.
use super::super::voice_shaping_rows::{ShapingRow, AMP_ENV_ROWS as ENV_ROWS};
use super::canonical::{enum_field, object_field, signed_field, unsigned_field};
use super::Value;
use crate::native_menu::{
    FILTER_ENV_AMOUNT_PCT, FILTER_KEY_TRACKING_PCT, FILTER_RESONANCE, NOTE_GATE_MS,
};
use crate::timing_units::NOTE_UNIT_OPTIONS;
use serde_json::Map;

pub(crate) const FILTER_TYPES: &[&str] = &["lowpass", "highpass", "bandpass", "notch"];

/// Gate Mode, Gate (0 for Off, or its range) and Gate Note, on an instrument or its MIDI Drum.
pub(super) fn validate_note_gate(gate: &Map<String, Value>, path: &str) -> Result<(), String> {
    enum_field(gate, "gateMode", path, &["ms", "note"])?;
    if gate.get("gateMs").and_then(Value::as_u64) != Some(0) {
        let (min, max) = NOTE_GATE_MS;
        unsigned_field(gate, "gateMs", path, min.into(), max.into())?;
    }
    enum_field(gate, "gateNote", path, NOTE_UNIT_OPTIONS)
}

pub(super) fn validate_amp(parent: &Map<String, Value>, path: &str) -> Result<(), String> {
    let Some(amp) = object_field(parent, "amp", path)? else {
        return Ok(());
    };
    let path = format!("{path}.amp");
    signed_field(amp, "gainPct", &path, 0, 100)?;
    signed_field(amp, "velocitySensitivityPct", &path, 0, 100)
}

pub(super) fn validate_velocity_levels(
    parent: &Map<String, Value>,
    path: &str,
) -> Result<(), String> {
    let Some(levels) = object_field(parent, "velocityLevels", path)? else {
        return Ok(());
    };
    let path = format!("{path}.velocityLevels");
    for key in ["high", "medium", "low"] {
        unsigned_field(levels, key, &path, 1, 127)?;
    }
    Ok(())
}

pub(super) fn validate_tile_level(tile: &Map<String, Value>, path: &str) -> Result<(), String> {
    if tile.get("level").is_some_and(|level| !level.is_null()) {
        enum_field(tile, "level", path, &["high", "medium", "low"])?;
    }
    Ok(())
}

pub(super) fn validate_voice_shaping(
    parent: &Map<String, Value>,
    path: &str,
) -> Result<(), String> {
    validate_env(parent, "ampEnv", path)?;
    validate_filter(parent, "filter", path)?;
    validate_env(parent, "filterEnv", path)
}

/// One-level rows (`index`, not `ampEnv.decayMs`) of a voice; a row that may go below zero
/// takes signed integers.
pub(super) fn validate_rows(
    voice: &Map<String, Value>,
    rows: &[ShapingRow],
    path: &str,
) -> Result<(), String> {
    for row in rows {
        let (min, max) = row.range;
        if min < 0 {
            signed_field(voice, row.path[0], path, i64::from(min), i64::from(max))?;
        } else {
            unsigned_range_field(voice, row.path[0], path, row.range)?;
        }
    }
    Ok(())
}

pub(super) fn validate_env(
    parent: &Map<String, Value>,
    key: &str,
    path: &str,
) -> Result<(), String> {
    let Some(env) = object_field(parent, key, path)? else {
        return Ok(());
    };
    let path = format!("{path}.{key}");
    for row in &ENV_ROWS {
        unsigned_range_field(env, row.path[1], &path, row.range)?;
    }
    Ok(())
}

fn validate_filter(parent: &Map<String, Value>, key: &str, path: &str) -> Result<(), String> {
    let Some(filter) = object_field(parent, key, path)? else {
        return Ok(());
    };
    let path = format!("{path}.{key}");
    enum_field(filter, "type", &path, FILTER_TYPES)?;
    unsigned_field(filter, "cutoffHz", &path, 20, 20000)?;
    let (min, max) = FILTER_RESONANCE;
    unsigned_field(filter, "resonance", &path, min as u64, max as u64)?;
    let (min, max) = FILTER_ENV_AMOUNT_PCT;
    signed_field(
        filter,
        "envAmountPct",
        &path,
        i64::from(min),
        i64::from(max),
    )?;
    unsigned_range_field(filter, "keyTrackingPct", &path, FILTER_KEY_TRACKING_PCT)
}

pub(super) fn unsigned_range_field(
    object: &Map<String, Value>,
    key: &str,
    path: &str,
    (min, max): (i32, i32),
) -> Result<(), String> {
    let bound = |value: i32| u64::try_from(value).unwrap_or(0);
    unsigned_field(object, key, path, bound(min), bound(max))
}
