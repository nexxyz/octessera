use super::super::json_voice_fields::JsonVoice;
use super::super::voice_param_rows::{sampler_row, synth_row};
use super::super::voice_shaping_rows::ShapingRow;
use super::super::{set_json_path_number, NativeInstrumentSlot, Value, PAN_POSITION_COUNT};
use crate::native_menu::{MIDI_DRUM_CHANNELS, NOTE_GATE_MS};
use std::sync::Arc;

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
    if let Some(row) = sampler_row(field) {
        row.set(instrument, row.row.numeric().binding_stored(value));
        return true;
    }
    if field.starts_with("vibrato.") {
        if instrument.vibrato.silences(field) {
            return false;
        }
        instrument.vibrato.set_number(field, value);
        return instrument.vibrato.number(field).is_some();
    }
    if field.starts_with("glide.") || field.starts_with("unison.") {
        instrument.glide_unison.set_number(field, value);
        return instrument.glide_unison.number(field).is_some();
    }
    match field {
        "mixer.volume" => instrument.volume = value.round().clamp(0.0, 100.0) as u8,
        "mixer.pan" => {
            instrument.pan_pos = value.round().clamp(0.0, f64::from(PAN_POSITION_COUNT - 1)) as u8
        }
        "synth.amp.gainPct" => {
            instrument.synth_gain_pct = value.round().clamp(0.0, 100.0) as u8;
            set_json_path_number(
                Arc::make_mut(&mut instrument.synth_config),
                &["amp", "gainPct"],
                f64::from(instrument.synth_gain_pct),
            );
        }
        field if field.starts_with("drum.voices.") => {
            let Some((voice, row)) = super::super::drum_config::voice_numeric_field(field) else {
                return false;
            };
            let (min, max) = row.range;
            let Some(selected) = Arc::make_mut(&mut instrument.drum_config)
                .get_mut("voices")
                .and_then(Value::as_array_mut)
                .and_then(|voices| voices.get_mut(voice))
            else {
                return false;
            };
            selected[row.path[0]] =
                super::super::json!(value.round().clamp(f64::from(min), f64::from(max)) as i32);
        }
        field if field.starts_with("synth.") => {
            let Some(numeric) = synth_row(&field[6..]).map(ShapingRow::numeric) else {
                return false;
            };
            set_json_path_number(
                Arc::make_mut(&mut instrument.synth_config),
                numeric.path,
                f64::from(numeric.binding_stored(value)),
            );
        }
        "sample.baseVelocity" => {
            instrument.sample_base_velocity = value.round().clamp(1.0, 127.0) as u8
        }
        "sample.selectedSlot" => {
            instrument.selected_sample_slot = value.round().clamp(1.0, 8.0) as usize - 1
        }
        "drum.baseVelocity" => {
            Arc::make_mut(&mut instrument.drum_config)["baseVelocity"] =
                super::super::json!(value.round().clamp(1.0, 127.0) as i32);
        }
        field if field.starts_with("drum.velocityLevels.") => {
            let level = &field["drum.velocityLevels.".len()..];
            if !matches!(level, "high" | "medium" | "low") {
                return false;
            }
            Arc::make_mut(&mut instrument.drum_config)["velocityLevels"][level] =
                super::super::json!(value.round().clamp(1.0, 127.0) as i32);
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
        "gateMs" => instrument.gate.ms = modulated_gate_ms(value),
        "midi.channel" => instrument.midi_channel = value.round().clamp(1.0, 16.0) as u8,
        "midiDrum.channel" => {
            let (min, max) = MIDI_DRUM_CHANNELS;
            instrument.midi_drum.settings.channel =
                value.round().clamp(f64::from(min), f64::from(max)) as u8;
        }
        "midiDrum.gateMs" => instrument.midi_drum.settings.gate.ms = modulated_gate_ms(value),
        "bend" => instrument.bend_pct = value.round().clamp(-100.0, 100.0) as i16,
        "midi.velocity" => instrument.midi_velocity = value.round().clamp(1.0, 127.0) as u8,
        _ => return false,
    }
    true
}

/// A modulated Gate: Off below half its smallest length, otherwise within its range.
fn modulated_gate_ms(value: f64) -> u16 {
    let (min, max) = NOTE_GATE_MS;
    if value < f64::from(min) / 2.0 {
        0
    } else {
        value.round().clamp(f64::from(min), f64::from(max)) as u16
    }
}
