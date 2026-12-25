//! The two drum kits an instrument can carry: the internal Drum's voices and pads, and the
//! MIDI Drum's channel, notes and pads.
use super::super::voice_param_rows::DRUM_VOICE_ROWS;
use super::canonical::{
    array_field, bool_field, enum_field, object_field, object_value, signed_field, unsigned_field,
};
use super::shared_voice_checks::{
    validate_amp, validate_note_gate, validate_pad_level, validate_rows, validate_velocity_levels,
    validate_voice_shaping,
};
use super::Value;
use crate::native_menu::{MIDI_DRUM_CHANNELS, MIDI_DRUM_NOTES, MIDI_DRUM_VELOCITIES};
use serde_json::Map;

pub(super) fn validate_drum(instrument: &Map<String, Value>, path: &str) -> Result<(), String> {
    let Some(drum) = object_field(instrument, "drum", path)? else {
        return Ok(());
    };
    let path = format!("{path}.drum");
    bool_field(drum, "followTranspose", &path)?;
    bool_field(drum, "followPitch", &path)?;
    unsigned_field(drum, "baseVelocity", &path, 1, 127)?;
    bool_field(drum, "velocityLevelsEnabled", &path)?;
    validate_velocity_levels(drum, &path)?;
    if let Some(voices) = array_field(drum, "voices", &path, 8)? {
        if voices.len() != 8 {
            return Err(format!("{path}.voices must contain eight voices"));
        }
        for (index, value) in voices.iter().enumerate() {
            let voice_path = format!("{path}.voices[{index}]");
            let voice = object_value(value, &voice_path)?;
            enum_field(
                voice,
                "sound",
                &voice_path,
                &super::super::drum_config::DRUM_SOUNDS,
            )?;
            validate_rows(voice, &DRUM_VOICE_ROWS, &voice_path)?;
        }
    }
    if let Some(assignments) = array_field(drum, "assignments", &path, 64)? {
        let mut seen = std::collections::BTreeSet::new();
        for (index, value) in assignments.iter().enumerate() {
            let pad_path = format!("{path}.assignments[{index}]");
            let pad = object_value(value, &pad_path)?;
            unsigned_field(pad, "x", &pad_path, 0, 7)?;
            unsigned_field(pad, "y", &pad_path, 0, 7)?;
            unsigned_field(pad, "voice", &pad_path, 0, 7)?;
            signed_field(pad, "tuneSemis", &pad_path, -24, 24)?;
            signed_field(pad, "tuneCents", &pad_path, -100, 100)?;
            validate_pad_level(pad, &pad_path)?;
            let x = pad
                .get("x")
                .and_then(Value::as_u64)
                .ok_or_else(|| format!("{pad_path}.x is required"))?;
            let y = pad
                .get("y")
                .and_then(Value::as_u64)
                .ok_or_else(|| format!("{pad_path}.y is required"))?;
            if !pad.contains_key("voice") {
                return Err(format!("{pad_path}.voice is required"));
            }
            if !seen.insert((x, y)) {
                return Err(format!("{pad_path} duplicates a drum tile"));
            }
        }
    }
    validate_amp(drum, &path)?;
    validate_voice_shaping(drum, &path)
}

pub(super) fn validate_midi_drum(
    instrument: &Map<String, Value>,
    path: &str,
) -> Result<(), String> {
    let Some(drum) = object_field(instrument, "midiDrum", path)? else {
        return Ok(());
    };
    let path = format!("{path}.midiDrum");
    bool_field(drum, "enabled", &path)?;
    validate_note_gate(drum, &path)?;
    for (key, (min, max)) in [
        ("channel", MIDI_DRUM_CHANNELS),
        ("tileNote", MIDI_DRUM_NOTES),
        ("tileVelocity", MIDI_DRUM_VELOCITIES),
    ] {
        unsigned_field(drum, key, &path, min.into(), max.into())?;
    }
    let mut seen = std::collections::BTreeSet::new();
    for (index, value) in array_field(drum, "assignments", &path, 64)?
        .unwrap_or_default()
        .iter()
        .enumerate()
    {
        let pad_path = format!("{path}.assignments[{index}]");
        let pad = object_value(value, &pad_path)?;
        for (key, (min, max)) in [
            ("x", (0, 7)),
            ("y", (0, 7)),
            ("note", MIDI_DRUM_NOTES),
            ("velocity", MIDI_DRUM_VELOCITIES),
        ] {
            if !pad.contains_key(key) {
                return Err(format!("{pad_path}.{key} is required"));
            }
            unsigned_field(pad, key, &pad_path, min.into(), max.into())?;
        }
        if !seen.insert((
            pad.get("x").and_then(Value::as_u64),
            pad.get("y").and_then(Value::as_u64),
        )) {
            return Err(format!("{pad_path} duplicates a MIDI Drum tile"));
        }
    }
    Ok(())
}
