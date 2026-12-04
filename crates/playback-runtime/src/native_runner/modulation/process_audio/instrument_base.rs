use super::super::super::json_voice_fields::JsonVoice;
use super::super::super::voice_param_rows::sampler_row;
use super::super::super::{
    cutoff_hz_to_display, synth_i32_at, synth_scalar_field, NativeInstrumentSlot, Value,
};

pub(super) fn instrument_numeric_value(
    instrument: &NativeInstrumentSlot,
    field: &str,
) -> Option<f64> {
    let json_voice = JsonVoice::numeric_field(field)
        .map(|(voice, numeric)| (json_number(voice.config(instrument), numeric.path), numeric));
    let sampler = || sampler_row(field).map(|row| ((row.get)(instrument), row.row.numeric()));
    if let Some((stored, numeric)) = json_voice.or_else(sampler) {
        let stored = stored?;
        return Some(if numeric.is_cutoff() {
            f64::from(numeric.menu_value(stored as i32))
        } else {
            stored
        });
    }
    if let Some((voice, row)) = super::super::super::drum_config::voice_numeric_field(field) {
        return json_number(instrument.drum_config.get("voices")?.get(voice)?, row.path);
    }
    if let Some(row) = synth_scalar_field(field) {
        let path = row.path;
        return match path {
            ["osc1" | "osc2", _] => json_number(&instrument.synth_config, path),
            [_, param] => Some(f64::from(synth_i32_at(
                instrument,
                path,
                missing_synth_base(param),
            ))),
            _ => None,
        };
    }
    let value = match field {
        "synth.amp.gainPct" => f64::from(instrument.synth_gain_pct),
        "synth.filter.cutoffHz" => f64::from(cutoff_hz_to_display(synth_i32_at(
            instrument,
            &["filter", "cutoffHz"],
            8000,
        ))),
        "synth.filter.resonance" => {
            f64::from(synth_i32_at(instrument, &["filter", "resonance"], 32))
        }
        "sample.baseVelocity" => f64::from(instrument.sample_base_velocity),
        "sample.velocityLevels.high" => f64::from(instrument.sample_velocity_high),
        "sample.velocityLevels.medium" => f64::from(instrument.sample_velocity_medium),
        "sample.velocityLevels.low" => f64::from(instrument.sample_velocity_low),
        "midi.channel" => f64::from(instrument.midi_channel),
        "midi.velocity" => f64::from(instrument.midi_velocity),
        _ => return None,
    };
    Some(value)
}

/// What a filter, amp or envelope modulation centers on when the saved synth config leaves
/// the row out.
fn missing_synth_base(param: &str) -> i32 {
    match param {
        "velocitySensitivityPct" => 100,
        "attackMs" => 10,
        "decayMs" => 100,
        "sustainPct" => 80,
        "releaseMs" => 300,
        _ => 0,
    }
}

fn json_number(value: &Value, path: &[&str]) -> Option<f64> {
    path.iter()
        .try_fold(value, |value, key| value.get(*key))
        .and_then(Value::as_f64)
}
