use super::super::json_voice_fields::{JsonVoice, NumericField};
use super::super::voice_shaping_rows::{shaping_row, ShapingRow};
use super::super::{
    set_json_path_number, synth_numeric_field, NativeInstrumentSlot, Value, PAN_POSITION_COUNT,
};
use crate::native_menu::SAMPLE_GAIN_MAX_PCT;

pub(in crate::native_runner) fn apply_instrument_numeric_binding_value(
    instrument: &mut NativeInstrumentSlot,
    field: &str,
    value: f64,
) -> bool {
    if let Some((voice, numeric)) = JsonVoice::numeric_field(field) {
        set_json_path_number(
            voice.config_mut(instrument),
            numeric.path,
            f64::from(numeric.binding_stored(value)),
        );
        return true;
    }
    match field {
        "mixer.volume" => instrument.volume = value.round().clamp(0.0, 100.0) as u8,
        "mixer.panPos" => {
            instrument.pan_pos = value.round().clamp(0.0, f64::from(PAN_POSITION_COUNT - 1)) as u8
        }
        "synth.amp.gainPct" => {
            instrument.synth_gain_pct = value.round().clamp(0.0, 100.0) as u8;
            set_json_path_number(
                &mut instrument.synth_config,
                &["amp", "gainPct"],
                f64::from(instrument.synth_gain_pct),
            );
        }
        field if field.starts_with("drum.voices.") => {
            let Some((voice, param, min, max)) =
                super::super::drum_config::voice_numeric_field(field)
            else {
                return false;
            };
            let Some(selected) = instrument
                .drum_config
                .get_mut("voices")
                .and_then(Value::as_array_mut)
                .and_then(|voices| voices.get_mut(voice))
            else {
                return false;
            };
            selected[param] =
                super::super::json!(value.round().clamp(f64::from(min), f64::from(max)) as i32);
        }
        field if field.starts_with("synth.") => {
            let Some(numeric) = shaping_row(&field[6..], true)
                .map(ShapingRow::numeric)
                .or_else(|| synth_numeric_field(field).map(NumericField::from))
            else {
                return false;
            };
            set_json_path_number(
                &mut instrument.synth_config,
                numeric.path,
                f64::from(numeric.binding_stored(value)),
            );
        }
        "sample.tuneSemis" => instrument.sample_tune_semis = value.round().clamp(-24.0, 24.0) as i8,
        "sample.amp.gainPct" => {
            instrument.sample_gain_pct =
                value.round().clamp(0.0, f64::from(SAMPLE_GAIN_MAX_PCT)) as u16
        }
        "sample.amp.velocitySensitivityPct" => {
            instrument.sample_amp_velocity_sensitivity_pct = value.round().clamp(0.0, 100.0) as u8
        }
        "sample.baseVelocity" => {
            instrument.sample_base_velocity = value.round().clamp(1.0, 127.0) as u8
        }
        "sample.selectedSlot" => {
            instrument.selected_sample_slot = value.round().clamp(1.0, 8.0) as usize - 1
        }
        "sample.velocityLevels.high" => {
            instrument.sample_velocity_high = value.round().clamp(1.0, 127.0) as u8
        }
        "sample.velocityLevels.medium" => {
            instrument.sample_velocity_medium = value.round().clamp(1.0, 127.0) as u8
        }
        "sample.velocityLevels.low" => {
            instrument.sample_velocity_low = value.round().clamp(1.0, 127.0) as u8
        }
        "sample.filter.cutoffHz" | "sample.filter.resonance" => {
            let Some(row) = shaping_row(&field[7..], false) else {
                return false;
            };
            set_json_path_number(
                &mut instrument.sample_filter,
                &row.path[1..],
                f64::from(ShapingRow::numeric(row).binding_stored(value)),
            );
        }
        "midi.channel" => instrument.midi_channel = value.round().clamp(1.0, 16.0) as u8,
        "midi.velocity" => instrument.midi_velocity = value.round().clamp(1.0, 127.0) as u8,
        _ => return false,
    }
    true
}
