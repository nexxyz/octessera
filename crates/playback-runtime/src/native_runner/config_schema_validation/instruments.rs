use super::super::InstrumentType;
use super::super::SYNTH_NUMERIC_FIELDS;
use super::canonical::{
    array_field, bool_field, enum_field, enum_value, object_field, object_value, signed_field,
    string_field, unsigned_field,
};
use super::Value;
use crate::native_menu::{
    ENV_ATTACK_MS, ENV_DECAY_MS, ENV_RELEASE_MS, ENV_SUSTAIN_PCT, FILTER_ENV_AMOUNT_PCT,
    FILTER_KEY_TRACKING_PCT, FILTER_RESONANCE, MIDI_DRUM_CHANNELS, MIDI_DRUM_DURATION_MS,
    MIDI_DRUM_NOTES, MIDI_DRUM_VELOCITIES, NOTE_GATE_MS,
};
use crate::timing_units::NOTE_UNIT_OPTIONS;
use platform_core::{NoteBehavior, INSTRUMENT_COUNT, PAN_POSITION_COUNT, SAMPLE_SLOT_COUNT};
use realtime_engine::synth::{MixerRoute, VoiceStealingMode};
use serde_json::Map;

const VELOCITY_CURVES: &[&str] = &["linear", "soft", "hard"];
pub(crate) const OSC_WAVEFORMS: &[&str] = &["sine", "triangle", "saw", "square", "pulse"];
pub(crate) const FILTER_TYPES: &[&str] = &["lowpass", "highpass", "bandpass", "notch"];

pub(super) fn validate_sound(runtime: &Map<String, Value>) -> Result<(), String> {
    let Some(sound) = object_field(runtime, "sound", "runtimeConfig")? else {
        return Ok(());
    };
    enum_field(
        sound,
        "velocityCurve",
        "runtimeConfig.sound",
        VELOCITY_CURVES,
    )?;
    enum_field(
        sound,
        "voiceStealingMode",
        "runtimeConfig.sound",
        &VoiceStealingMode::ALL.map(VoiceStealingMode::wire_name),
    )?;
    enum_field(
        sound,
        "optimizeFor",
        "runtimeConfig.sound",
        &["latency", "capacity"],
    )?;
    Ok(())
}

pub(super) fn validate_instruments(runtime: &Map<String, Value>) -> Result<(), String> {
    let Some(instruments) = array_field(runtime, "instruments", "runtimeConfig", INSTRUMENT_COUNT)?
    else {
        return Ok(());
    };
    for (index, value) in instruments.iter().enumerate() {
        let path = format!("runtimeConfig.instruments[{index}]");
        let instrument = object_value(value, &path)?;
        enum_field(
            instrument,
            "type",
            &path,
            &InstrumentType::ALL.map(InstrumentType::wire_name),
        )?;
        enum_field(
            instrument,
            "noteBehavior",
            &path,
            &NoteBehavior::ALL.map(NoteBehavior::wire_name),
        )?;
        enum_field(instrument, "noteOff", &path, &NOTE_OFF_MODES)?;
        enum_field(instrument, "gateMode", &path, &["ms", "note"])?;
        let (gate_min, gate_max) = NOTE_GATE_MS;
        unsigned_field(
            instrument,
            "gateMs",
            &path,
            gate_min.into(),
            gate_max.into(),
        )?;
        enum_field(instrument, "gateNote", &path, NOTE_UNIT_OPTIONS)?;
        string_field(instrument, "name", &path)?;
        bool_field(instrument, "autoName", &path)?;
        if let Some(mixer) = object_field(instrument, "mixer", &path)? {
            let mixer_path = format!("{path}.mixer");
            unsigned_field(mixer, "volume", &mixer_path, 0, 100)?;
            unsigned_field(
                mixer,
                "panPos",
                &mixer_path,
                0,
                (PAN_POSITION_COUNT - 1) as u64,
            )?;
            validate_route(mixer, &mixer_path)?;
        }
        if let Some(stamp) = object_field(instrument, "tileStamp", &path)? {
            let stamp_path = format!("{path}.tileStamp");
            signed_field(stamp, "tuneSemis", &stamp_path, -24, 24)?;
            signed_field(stamp, "tuneCents", &stamp_path, -100, 100)?;
            if stamp.get("level").is_some_and(|level| !level.is_null()) {
                enum_field(stamp, "level", &stamp_path, &["high", "medium", "low"])?;
            }
        }
        validate_sample(instrument, &path)?;
        validate_synth(instrument, &path)?;
        validate_fm(instrument, &path)?;
        validate_pluck(instrument, &path)?;
        validate_drum(instrument, &path)?;
        validate_midi_drum(instrument, &path)?;
        if let Some(midi) = object_field(instrument, "midi", &path)? {
            let midi_path = format!("{path}.midi");
            bool_field(midi, "enabled", &midi_path)?;
            unsigned_field(midi, "channel", &midi_path, 1, 16)?;
            unsigned_field(midi, "velocity", &midi_path, 1, 127)?;
        }
    }
    Ok(())
}

fn validate_sample(instrument: &Map<String, Value>, path: &str) -> Result<(), String> {
    let Some(sample) = object_field(instrument, "sample", path)? else {
        return Ok(());
    };
    let path = format!("{path}.sample");
    unsigned_field(
        sample,
        "selectedSlot",
        &path,
        0,
        (SAMPLE_SLOT_COUNT - 1) as u64,
    )?;
    unsigned_field(sample, "baseVelocity", &path, 1, 127)?;
    bool_field(sample, "followTranspose", &path)?;
    bool_field(sample, "followPitch", &path)?;
    signed_field(sample, "tuneSemis", &path, -24, 24)?;
    if let Some(slots) = array_field(sample, "slots", &path, SAMPLE_SLOT_COUNT)? {
        for (index, value) in slots.iter().enumerate() {
            let slot = object_value(value, &format!("{path}.slots[{index}]"))?;
            if let Some(value) = slot.get("path") {
                if !value.is_null() && !value.is_string() {
                    return Err(format!(
                        "{path}.slots[{index}].path must be a string or null"
                    ));
                }
            }
            validate_sample_slot_playback(slot, &format!("{path}.slots[{index}]"))?;
        }
    }
    if let Some(assignments) = array_field(sample, "assignments", &path, usize::MAX)? {
        for (index, value) in assignments.iter().enumerate() {
            let assignment = object_value(value, &format!("{path}.assignments[{index}]"))?;
            let assignment_path = format!("{path}.assignments[{index}]");
            unsigned_field(assignment, "x", &assignment_path, 0, 7)?;
            unsigned_field(assignment, "y", &assignment_path, 0, 7)?;
            unsigned_field(
                assignment,
                "sampleSlot",
                &assignment_path,
                0,
                (SAMPLE_SLOT_COUNT - 1) as u64,
            )?;
            signed_field(assignment, "tuneSemis", &assignment_path, -24, 24)?;
            signed_field(assignment, "tuneCents", &assignment_path, -100, 100)?;
            if let Some(level) = assignment.get("level") {
                if !level.is_null() {
                    enum_value(
                        level,
                        &format!("{assignment_path}.level"),
                        &["high", "medium", "low"],
                    )?;
                }
            }
        }
    }
    if let Some(amp) = object_field(sample, "amp", &path)? {
        let max = u64::from(crate::native_menu::SAMPLE_GAIN_MAX_PCT);
        unsigned_field(amp, "gainPct", &format!("{path}.amp"), 0, max)?;
        unsigned_field(
            amp,
            "velocitySensitivityPct",
            &format!("{path}.amp"),
            0,
            100,
        )?;
    }
    validate_env(sample, "ampEnv", &path)?;
    validate_filter(sample, "filter", &path)?;
    validate_env(sample, "filterEnv", &path)?;
    if let Some(levels) = object_field(sample, "velocityLevels", &path)? {
        for key in ["high", "medium", "low"] {
            unsigned_field(levels, key, &format!("{path}.velocityLevels"), 1, 127)?;
        }
    }
    Ok(())
}

fn validate_synth(instrument: &Map<String, Value>, path: &str) -> Result<(), String> {
    let Some(synth) = object_field(instrument, "synth", path)? else {
        return Ok(());
    };
    let path = format!("{path}.synth");
    for osc in ["osc1", "osc2"] {
        if let Some(value) = object_field(synth, osc, &path)? {
            let osc_path = format!("{path}.{osc}");
            enum_field(value, "waveform", &osc_path, OSC_WAVEFORMS)?;
            for (suffix, _, (min, max)) in SYNTH_NUMERIC_FIELDS {
                if let Some(field) = suffix
                    .strip_prefix(osc)
                    .and_then(|rest| rest.strip_prefix('.'))
                {
                    signed_field(value, field, &osc_path, i64::from(*min), i64::from(*max))?;
                }
            }
        }
    }
    if let Some(amp) = object_field(synth, "amp", &path)? {
        signed_field(amp, "gainPct", &format!("{path}.amp"), 0, 100)?;
        signed_field(
            amp,
            "velocitySensitivityPct",
            &format!("{path}.amp"),
            0,
            100,
        )?;
    }
    validate_env(synth, "ampEnv", &path)?;
    validate_filter(synth, "filter", &path)?;
    validate_env(synth, "filterEnv", &path)
}

fn validate_fm(instrument: &Map<String, Value>, path: &str) -> Result<(), String> {
    let Some(fm) = object_field(instrument, "fm", path)? else {
        return Ok(());
    };
    let path = format!("{path}.fm");
    enum_field(
        fm,
        "ratio",
        &path,
        &["0.5", "1", "2", "3", "4", "5", "6", "8"],
    )?;
    signed_field(fm, "ratioFineCents", &path, -100, 100)?;
    unsigned_field(fm, "index", &path, 0, 100)?;
    unsigned_field(fm, "velocityToIndexPct", &path, 0, 100)?;
    unsigned_field(fm, "modShapePct", &path, 0, 100)?;
    unsigned_field(fm, "modMixPct", &path, 0, 100)?;
    validate_env(fm, "indexEnv", &path)?;
    if let Some(amp) = object_field(fm, "amp", &path)? {
        signed_field(amp, "gainPct", &format!("{path}.amp"), 0, 100)?;
        signed_field(
            amp,
            "velocitySensitivityPct",
            &format!("{path}.amp"),
            0,
            100,
        )?;
    }
    validate_env(fm, "ampEnv", &path)?;
    validate_filter(fm, "filter", &path)?;
    validate_env(fm, "filterEnv", &path)
}

fn validate_pluck(instrument: &Map<String, Value>, path: &str) -> Result<(), String> {
    let Some(pluck) = object_field(instrument, "pluck", path)? else {
        return Ok(());
    };
    let path = format!("{path}.pluck");
    unsigned_field(pluck, "decayMs", &path, 100, 5000)?;
    unsigned_field(pluck, "brightnessPct", &path, 0, 100)?;
    unsigned_field(pluck, "pickPositionPct", &path, 5, 50)?;
    unsigned_field(pluck, "pickDepthPct", &path, 0, 100)?;
    unsigned_field(pluck, "dispersionPct", &path, 0, 100)?;
    unsigned_field(pluck, "bodyAmountPct", &path, 0, 100)?;
    unsigned_field(pluck, "bodyFrequencyHz", &path, 100, 2000)?;
    if let Some(amp) = object_field(pluck, "amp", &path)? {
        signed_field(amp, "gainPct", &format!("{path}.amp"), 0, 100)?;
        signed_field(
            amp,
            "velocitySensitivityPct",
            &format!("{path}.amp"),
            0,
            100,
        )?;
    }
    validate_env(pluck, "ampEnv", &path)?;
    validate_filter(pluck, "filter", &path)?;
    validate_env(pluck, "filterEnv", &path)
}

/// Whether a Drum or Sampler note-off cuts its tile's sound or leaves it to ring out.
const NOTE_OFF_MODES: [&str; 2] = ["cut", "ignore"];

fn validate_drum(instrument: &Map<String, Value>, path: &str) -> Result<(), String> {
    let Some(drum) = object_field(instrument, "drum", path)? else {
        return Ok(());
    };
    let path = format!("{path}.drum");
    bool_field(drum, "followTranspose", &path)?;
    bool_field(drum, "followPitch", &path)?;
    if let Some(levels) = object_field(drum, "velocityLevels", &path)? {
        for key in ["high", "medium", "low"] {
            unsigned_field(levels, key, &format!("{path}.velocityLevels"), 1, 127)?;
        }
    }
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
            signed_field(voice, "tuneSemis", &voice_path, -12, 12)?;
            unsigned_field(voice, "decayMs", &voice_path, 20, 2000)?;
            unsigned_field(voice, "tonePct", &voice_path, 0, 100)?;
            unsigned_field(voice, "attackMs", &voice_path, 0, 50)?;
            unsigned_field(voice, "sweepSemis", &voice_path, 0, 36)?;
            unsigned_field(voice, "sweepMs", &voice_path, 0, 200)?;
            unsigned_field(voice, "noiseMixPct", &voice_path, 0, 100)?;
            unsigned_field(voice, "levelPct", &voice_path, 0, 100)?;
        }
    }
    if let Some(assignments) = array_field(drum, "assignments", &path, 64)? {
        let mut seen = std::collections::BTreeSet::new();
        for (index, value) in assignments.iter().enumerate() {
            let tile_path = format!("{path}.assignments[{index}]");
            let tile = object_value(value, &tile_path)?;
            unsigned_field(tile, "x", &tile_path, 0, 7)?;
            unsigned_field(tile, "y", &tile_path, 0, 7)?;
            unsigned_field(tile, "voice", &tile_path, 0, 7)?;
            signed_field(tile, "tuneSemis", &tile_path, -24, 24)?;
            signed_field(tile, "tuneCents", &tile_path, -100, 100)?;
            if let Some(level) = tile.get("level") {
                if !level.is_null() {
                    enum_value(
                        level,
                        &format!("{tile_path}.level"),
                        &["high", "medium", "low"],
                    )?;
                }
            }
            let x = tile
                .get("x")
                .and_then(Value::as_u64)
                .ok_or_else(|| format!("{tile_path}.x is required"))?;
            let y = tile
                .get("y")
                .and_then(Value::as_u64)
                .ok_or_else(|| format!("{tile_path}.y is required"))?;
            if !tile.contains_key("voice") {
                return Err(format!("{tile_path}.voice is required"));
            }
            if !seen.insert((x, y)) {
                return Err(format!("{tile_path} duplicates a drum tile"));
            }
        }
    }
    if let Some(amp) = object_field(drum, "amp", &path)? {
        signed_field(amp, "gainPct", &format!("{path}.amp"), 0, 100)?;
        signed_field(
            amp,
            "velocitySensitivityPct",
            &format!("{path}.amp"),
            0,
            100,
        )?;
    }
    validate_env(drum, "ampEnv", &path)?;
    validate_filter(drum, "filter", &path)?;
    validate_env(drum, "filterEnv", &path)
}

fn validate_midi_drum(instrument: &Map<String, Value>, path: &str) -> Result<(), String> {
    let Some(drum) = object_field(instrument, "midiDrum", path)? else {
        return Ok(());
    };
    let path = format!("{path}.midiDrum");
    bool_field(drum, "enabled", &path)?;
    for (key, (min, max)) in [
        ("channel", MIDI_DRUM_CHANNELS),
        ("durationMs", MIDI_DRUM_DURATION_MS),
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
        let tile_path = format!("{path}.assignments[{index}]");
        let tile = object_value(value, &tile_path)?;
        for (key, (min, max)) in [
            ("x", (0, 7)),
            ("y", (0, 7)),
            ("note", MIDI_DRUM_NOTES),
            ("velocity", MIDI_DRUM_VELOCITIES),
        ] {
            if !tile.contains_key(key) {
                return Err(format!("{tile_path}.{key} is required"));
            }
            unsigned_field(tile, key, &tile_path, min.into(), max.into())?;
        }
        if !seen.insert((
            tile.get("x").and_then(Value::as_u64),
            tile.get("y").and_then(Value::as_u64),
        )) {
            return Err(format!("{tile_path} duplicates a MIDI Drum tile"));
        }
    }
    Ok(())
}

fn validate_sample_slot_playback(slot: &Map<String, Value>, path: &str) -> Result<(), String> {
    enum_field(slot, "loop", path, &crate::native_menu::SAMPLE_LOOP_MODES)?;
    let start_max = u64::from(crate::native_menu::SAMPLE_START_MAX_PCT);
    unsigned_field(slot, "startPct", path, 0, start_max)?;
    unsigned_field(slot, "loopStartPct", path, 0, start_max)?;
    unsigned_field(slot, "loopEndPct", path, 1, 100)?;
    let fade_max = u64::from(crate::native_menu::SAMPLE_LOOP_FADE_MAX_MS);
    unsigned_field(slot, "loopFadeMs", path, 0, fade_max)?;
    let pct = |key: &str, fallback: u64| slot.get(key).and_then(Value::as_u64).unwrap_or(fallback);
    if pct("loopEndPct", 100) <= pct("loopStartPct", 0) {
        return Err(format!("{path}.loopEndPct must be above loopStartPct"));
    }
    Ok(())
}

fn validate_env(parent: &Map<String, Value>, key: &str, path: &str) -> Result<(), String> {
    let Some(env) = object_field(parent, key, path)? else {
        return Ok(());
    };
    let path = format!("{path}.{key}");
    for (field, range) in [
        ("attackMs", ENV_ATTACK_MS),
        ("decayMs", ENV_DECAY_MS),
        ("sustainPct", ENV_SUSTAIN_PCT),
        ("releaseMs", ENV_RELEASE_MS),
    ] {
        unsigned_range_field(env, field, &path, range)?;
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

fn unsigned_range_field(
    object: &Map<String, Value>,
    key: &str,
    path: &str,
    (min, max): (i32, i32),
) -> Result<(), String> {
    let bound = |value: i32| u64::try_from(value).unwrap_or(0);
    unsigned_field(object, key, path, bound(min), bound(max))
}

fn validate_route(object: &Map<String, Value>, path: &str) -> Result<(), String> {
    let Some(value) = object.get("route") else {
        return Ok(());
    };
    let route = value
        .as_str()
        .ok_or_else(|| format!("{path}.route must be a string"))?;
    if MixerRoute::from_wire_name(route).is_none() {
        return Err(format!("{path}.route has unknown route `{route}`"));
    }
    Ok(())
}
