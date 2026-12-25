use super::super::super::json_voice_fields::{JsonVoice, NumericField};
use super::super::super::voice_param_rows::sampler_row;
use super::super::super::{synth_i32_at, synth_scalar_field, NativeInstrumentSlot, Value};

pub(super) fn instrument_numeric_value(
    instrument: &NativeInstrumentSlot,
    field: &str,
) -> Option<f64> {
    if let Some((voice, numeric)) = JsonVoice::numeric_field(field) {
        let stored = json_number(voice.config(instrument), numeric.path)?;
        return Some(menu_position(numeric, stored));
    }
    if let Some(row) = sampler_row(field) {
        let stored = row.get(instrument);
        return Some(menu_position(row.row.numeric(), stored));
    }
    if let Some(stored) = instrument.vibrato.number(field) {
        return Some(stored);
    }
    if let Some(stored) = instrument.glide_unison.number(field) {
        return Some(stored);
    }
    if let Some((voice, row)) = super::super::super::drum_config::voice_numeric_field(field) {
        return json_number(instrument.drum_config.get("voices")?.get(voice)?, row.path);
    }
    if let Some(row) = synth_scalar_field(field) {
        let path = row.path;
        return match path {
            ["osc1" | "osc2", _] => json_number(&instrument.synth_config, path),
            _ => Some(menu_position(
                row.numeric(),
                f64::from(synth_i32_at(instrument, path, row.default)),
            )),
        };
    }
    let value = match field {
        "synth.amp.gainPct" => f64::from(instrument.synth_gain_pct),
        "sample.baseVelocity" => f64::from(instrument.sample_base_velocity),
        "sample.velocityLevels.high" => f64::from(instrument.sample_velocity_high),
        "sample.velocityLevels.medium" => f64::from(instrument.sample_velocity_medium),
        "sample.velocityLevels.low" => f64::from(instrument.sample_velocity_low),
        "velocityScalePct" => f64::from(instrument.velocity_shape.scale_pct),
        "gateMs" => f64::from(instrument.gate.ms),
        "midi.channel" => f64::from(instrument.midi_channel),
        "midi.velocity" => f64::from(instrument.midi_velocity),
        "bend" => f64::from(instrument.bend_pct),
        _ => return None,
    };
    Some(value)
}

/// Cutoff modulates in menu positions; every other row in its stored value.
fn menu_position(numeric: NumericField, stored: f64) -> f64 {
    if numeric.is_cutoff() {
        f64::from(numeric.menu_value(stored as i32))
    } else {
        stored
    }
}

fn json_number(value: &Value, path: &[&str]) -> Option<f64> {
    path.iter()
        .try_fold(value, |value, key| value.get(*key))
        .and_then(Value::as_f64)
}
