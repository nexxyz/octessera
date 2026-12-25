use super::super::velocity_shape::{CURVE_FIELD, CURVE_IDS, MAX_SCALE_PCT, SCALE_FIELD};
use super::super::voice_param_rows::{
    FM_RATIOS, FM_TONE_ROWS, OSC1_ROWS, OSC2_ROWS, PLUCK_STRING_ROWS, SAMPLE_GAIN_ROW,
    SAMPLE_TUNE_ROW,
};
use super::super::voice_shaping_rows::VEL_SENS_ROW;
use super::super::InstrumentType;
use super::canonical::{
    array_field, bool_field, enum_field, object_field, object_value, signed_field, string_field,
    unsigned_field,
};
use super::drums::{validate_drum, validate_midi_drum};
use super::shared_voice_checks::{
    unsigned_range_field, validate_amp, validate_env, validate_note_gate, validate_pad_level,
    validate_rows, validate_velocity_levels, validate_voice_shaping,
};
use super::Value;
use platform_core::{NoteBehavior, INSTRUMENT_COUNT, PAN_POSITION_COUNT, SAMPLE_SLOT_COUNT};
use realtime_engine::synth::{MixerRoute, VoiceStealingMode};
use serde_json::Map;

pub(crate) const OSC_WAVEFORMS: &[&str] = &["sine", "triangle", "saw", "square", "pulse"];

pub(super) fn validate_sound(runtime: &Map<String, Value>) -> Result<(), String> {
    let Some(sound) = object_field(runtime, "sound", "runtimeConfig")? else {
        return Ok(());
    };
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
        unsigned_field(instrument, SCALE_FIELD, &path, 0, MAX_SCALE_PCT.into())?;
        enum_field(instrument, CURVE_FIELD, &path, &CURVE_IDS)?;
        unsigned_field(
            instrument,
            "bendRange",
            &path,
            0,
            crate::native_runner::slot_bend::MAX_BEND_RANGE.into(),
        )?;
        if let Some(vibrato) = object_field(instrument, "vibrato", &path)? {
            let vibrato_path = format!("{path}.vibrato");
            bool_field(vibrato, "enabled", &vibrato_path)?;
            bool_field(vibrato, "phaseLock", &vibrato_path)?;
            unsigned_field(vibrato, "rateMode", &vibrato_path, 0, 1)?;
            for row in &super::super::vibrato::VIBRATO_ROWS {
                unsigned_field(
                    vibrato,
                    row.path[0],
                    &vibrato_path,
                    row.range.0 as u64,
                    row.range.1 as u64,
                )?;
            }
        }
        validate_glide_unison(instrument, &path)?;
        validate_note_gate(instrument, &path)?;
        string_field(instrument, "name", &path)?;
        bool_field(instrument, "autoName", &path)?;
        if let Some(mixer) = object_field(instrument, "mixer", &path)? {
            let mixer_path = format!("{path}.mixer");
            unsigned_field(mixer, "volume", &mixer_path, 0, 100)?;
            unsigned_field(
                mixer,
                "pan",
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
            validate_pad_level(stamp, &stamp_path)?;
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
    validate_rows(sample, &[SAMPLE_TUNE_ROW], &path)?;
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
            validate_pad_level(assignment, &assignment_path)?;
        }
    }
    if let Some(amp) = object_field(sample, "amp", &path)? {
        let amp_path = format!("{path}.amp");
        unsigned_range_field(amp, "gainPct", &amp_path, SAMPLE_GAIN_ROW.range)?;
        unsigned_range_field(amp, "velocitySensitivityPct", &amp_path, VEL_SENS_ROW.range)?;
    }
    validate_voice_shaping(sample, &path)?;
    validate_velocity_levels(sample, &path)?;
    Ok(())
}

fn validate_synth(instrument: &Map<String, Value>, path: &str) -> Result<(), String> {
    let Some(synth) = object_field(instrument, "synth", path)? else {
        return Ok(());
    };
    let path = format!("{path}.synth");
    for (osc, rows) in [("osc1", &OSC1_ROWS), ("osc2", &OSC2_ROWS)] {
        if let Some(value) = object_field(synth, osc, &path)? {
            let osc_path = format!("{path}.{osc}");
            enum_field(value, "waveform", &osc_path, OSC_WAVEFORMS)?;
            for row in rows {
                let (min, max) = row.range;
                signed_field(
                    value,
                    row.path[1],
                    &osc_path,
                    i64::from(min),
                    i64::from(max),
                )?;
            }
        }
    }
    validate_amp(synth, &path)?;
    validate_voice_shaping(synth, &path)
}

fn validate_fm(instrument: &Map<String, Value>, path: &str) -> Result<(), String> {
    let Some(fm) = object_field(instrument, "fm", path)? else {
        return Ok(());
    };
    let path = format!("{path}.fm");
    enum_field(fm, "ratio", &path, &FM_RATIOS)?;
    validate_rows(fm, &FM_TONE_ROWS, &path)?;
    validate_env(fm, "indexEnv", &path)?;
    validate_amp(fm, &path)?;
    validate_voice_shaping(fm, &path)
}

fn validate_pluck(instrument: &Map<String, Value>, path: &str) -> Result<(), String> {
    let Some(pluck) = object_field(instrument, "pluck", path)? else {
        return Ok(());
    };
    let path = format!("{path}.pluck");
    validate_rows(pluck, &PLUCK_STRING_ROWS, &path)?;
    validate_amp(pluck, &path)?;
    validate_voice_shaping(pluck, &path)
}

/// Whether a One-Shot instrument's note-off cuts its sound or leaves it to ring out.
const NOTE_OFF_MODES: [&str; 2] = ["cut", "ignore"];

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

/// A slot's `glide` and `unison` objects and its `maxVoices`: Mode by name, every number inside
/// its row.
fn validate_glide_unison(instrument: &Map<String, Value>, path: &str) -> Result<(), String> {
    use super::super::glide_unison::{
        GLIDE_MODES, GLIDE_UNISON_ROWS, MAX_VOICES, MAX_VOICES_FIELD,
    };
    let (min, max) = GLIDE_UNISON_ROWS[MAX_VOICES].range;
    unsigned_field(instrument, MAX_VOICES_FIELD, path, min as u64, max as u64)?;
    for group in ["glide", "unison"] {
        let Some(object) = object_field(instrument, group, path)? else {
            continue;
        };
        let group_path = format!("{path}.{group}");
        if group == "glide" {
            enum_field(object, "mode", &group_path, &GLIDE_MODES)?;
        }
        for row in GLIDE_UNISON_ROWS.iter().filter(|row| row.path[0] == group) {
            unsigned_field(
                object,
                row.path[1],
                &group_path,
                row.range.0 as u64,
                row.range.1 as u64,
            )?;
        }
    }
    Ok(())
}
