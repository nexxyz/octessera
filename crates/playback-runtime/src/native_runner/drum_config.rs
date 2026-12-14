use super::json_voice_fields::NumericField;
use super::voice_param_rows::DRUM_VOICE_ROWS;
use super::voice_shaping_rows::{row_in, shaping_row, ShapingRow, FILTER_ENV_ROWS};
use super::{json, synth_default_config, Value};

pub(crate) const DRUM_SOUNDS: [&str; 8] = [
    "kick",
    "snare",
    "closed_hat",
    "open_hat",
    "low_tom",
    "high_tom",
    "clap",
    "rim",
];
const DRUM_DECAY_MS: [u16; 8] = [420, 220, 85, 650, 500, 320, 240, 95];
const DRUM_TONE_PCT: [u8; 8] = [35, 70, 90, 85, 50, 60, 80, 80];
const DRUM_SWEEP_SEMIS: [u8; 8] = [24, 3, 0, 0, 8, 6, 0, 0];
const DRUM_SWEEP_MS: [u8; 8] = [55, 25, 0, 0, 70, 50, 0, 0];
const DRUM_NOISE_MIX_PCT: [u8; 8] = [12, 80, 95, 95, 15, 15, 95, 35];
/// Where a new kit starts Base Vel; a store saved before the row existed gets 127 instead, from
/// `added_config_keys`, so its tiles play as they did.
pub(crate) const DEFAULT_BASE_VELOCITY: u8 = 96;
const DRUM_VELOCITY_LEVELS: [(&str, u8); 3] = [("high", 120), ("medium", 85), ("low", 45)];
/// The General MIDI percussion note each Sound sends under Send MIDI: all inst.
const DRUM_SOUND_MIDI_NOTES: [u8; 8] = [36, 38, 42, 46, 45, 50, 39, 37];

/// The GM note of a kit voice's current Sound, which a hit of that voice copies to MIDI out.
pub(super) fn drum_voice_midi_note(drum: &Value, voice: u8) -> u8 {
    let sound = drum
        .get("voices")
        .and_then(|voices| voices.get(usize::from(voice)))
        .and_then(|voice| voice.get("sound"))
        .and_then(Value::as_str);
    let index = sound
        .and_then(|sound| DRUM_SOUNDS.iter().position(|id| *id == sound))
        .unwrap_or(usize::from(voice).min(DRUM_SOUNDS.len() - 1));
    DRUM_SOUND_MIDI_NOTES[index]
}

pub(crate) fn drum_voice_default(sound: &str) -> Option<Value> {
    let index = DRUM_SOUNDS.iter().position(|id| *id == sound)?;
    Some(json!({
        "sound": sound,
        "tuneSemis": 0,
        "decayMs": DRUM_DECAY_MS[index],
        "tonePct": DRUM_TONE_PCT[index],
        "attackMs": 0,
        "sweepSemis": DRUM_SWEEP_SEMIS[index],
        "sweepMs": DRUM_SWEEP_MS[index],
        "noiseMixPct": DRUM_NOISE_MIX_PCT[index],
        "levelPct": 100,
    }))
}

pub(super) fn normalize_complete_voice_bank(payload: &mut Value) {
    let Some(instruments) = payload
        .get_mut("runtimeConfig")
        .and_then(|runtime| runtime.get_mut("instruments"))
        .and_then(Value::as_array_mut)
    else {
        return;
    };
    for instrument in instruments {
        if let Some(drum) = instrument.get_mut("drum").and_then(Value::as_object_mut) {
            drum.entry("velocityLevels")
                .or_insert_with(drum_velocity_levels_default);
            drum.entry("followTranspose").or_insert(Value::Bool(false));
            drum.entry("followPitch").or_insert(Value::Bool(false));
        }
        let Some(voices) = instrument
            .get_mut("drum")
            .and_then(|drum| drum.get_mut("voices"))
            .and_then(Value::as_array_mut)
        else {
            continue;
        };
        if voices.len() != DRUM_SOUNDS.len()
            || !voices.iter().all(|voice| {
                ["sound", "tuneSemis", "decayMs", "tonePct", "attackMs"]
                    .iter()
                    .all(|field| voice.get(field).is_some())
                    && voice
                        .get("sound")
                        .and_then(Value::as_str)
                        .is_some_and(|sound| DRUM_SOUNDS.contains(&sound))
            })
        {
            continue;
        }
        for voice in voices {
            let sound = voice["sound"].as_str().expect("validated drum sound");
            let defaults = drum_voice_default(sound).expect("validated drum sound");
            let object = voice.as_object_mut().expect("validated drum voice object");
            for field in ["sweepSemis", "sweepMs", "noiseMixPct", "levelPct"] {
                if !object.contains_key(field) {
                    object.insert(field.into(), defaults[field].clone());
                }
            }
        }
    }
}

pub(super) fn drum_default_config() -> Value {
    let synth = synth_default_config();
    json!({
        "voices": DRUM_SOUNDS.iter().map(|sound| drum_voice_default(sound).expect("fixed drum sound")).collect::<Vec<_>>(),
        "assignments": [],
        "velocityLevels": drum_velocity_levels_default(),
        "baseVelocity": DEFAULT_BASE_VELOCITY,
        "velocityLevelsEnabled": true,
        "followTranspose": false,
        "followPitch": false,
        "amp": { "gainPct": 80, "velocitySensitivityPct": 100 },
        "ampEnv": { "attackMs": 0, "decayMs": 0, "sustainPct": 100, "releaseMs": 30 },
        "filter": {
            "type": "lowpass",
            "cutoffHz": 20_000,
            "resonance": 0,
            "envAmountPct": 0,
            "keyTrackingPct": 0
        },
        "filterEnv": synth["filterEnv"],
    })
}

fn drum_velocity_levels_default() -> Value {
    Value::Object(
        DRUM_VELOCITY_LEVELS
            .iter()
            .map(|(level, velocity)| ((*level).into(), (*velocity).into()))
            .collect(),
    )
}

/// The velocity a stamped Drum tile level stands for; `None` for Base and unknown levels.
pub(super) fn drum_velocity_level(drum_config: &Value, level: &str) -> Option<u8> {
    let default = DRUM_VELOCITY_LEVELS
        .iter()
        .find(|(name, _)| *name == level)?
        .1;
    Some(
        drum_config["velocityLevels"][level]
            .as_u64()
            .map_or(default, |velocity| velocity.clamp(1, 127) as u8),
    )
}

/// The velocity a kit's Base tiles play, and every tile while its Vel Levels is off, before the
/// trigger velocity scales it.
pub(super) fn drum_base_velocity(drum_config: &Value) -> u8 {
    drum_config["baseVelocity"]
        .as_u64()
        .map_or(DEFAULT_BASE_VELOCITY, |velocity| {
            velocity.clamp(1, 127) as u8
        })
}

/// Whether a kit's stamped High, Medium and Low tiles play their Vel Levels.
pub(crate) fn drum_velocity_levels_enabled(drum_config: &Value) -> bool {
    drum_config["velocityLevelsEnabled"]
        .as_bool()
        .unwrap_or(true)
}

/// The voice and row of a kit voice's Edit row (`drum.voices.0.decayMs`).
pub(super) fn voice_numeric_field(field: &str) -> Option<(usize, &'static ShapingRow)> {
    let (voice, param) = field.strip_prefix("drum.voices.")?.split_once('.')?;
    let voice = voice.parse::<usize>().ok()?;
    if voice >= DRUM_SOUNDS.len() {
        return None;
    }
    Some((voice, row_in(&DRUM_VOICE_ROWS, param)?))
}

/// A Drum kit's shared Filter, Level and Filter Env rows (`drum.filter.cutoffHz`); its amp
/// envelope has no page.
pub(super) fn common_row(field: &str) -> Option<&'static ShapingRow> {
    let field = field.strip_prefix("drum.")?;
    shaping_row(field, false).or_else(|| row_in(&FILTER_ENV_ROWS, field))
}

pub(super) fn common_numeric_field(field: &str) -> Option<NumericField> {
    common_row(field).map(ShapingRow::numeric)
}
