use super::super::{
    apply_instrument_numeric_binding_value, set_json_path_string, synth_string_at, value_string_at,
    MixerRoute, Value, FILTER_TYPES, OSC_WAVEFORMS,
};
use crate::native_menu::{SAMPLE_LOOP_MODES, SAMPLE_START_MAX_PCT};
use crate::native_runner::voice_param_rows::FM_RATIOS;
use crate::native_runner::InstrumentType;
use platform_core::NoteBehavior;
use std::sync::Arc;

/// A Sampler slot's Start or Loop; its other rows are no binding targets.
fn apply_sample_slot_binding_value(
    instrument: &mut super::super::NativeInstrumentSlot,
    field: &str,
    value: &Value,
) -> bool {
    let Some(slot) = field
        .strip_prefix("sample.slots.")
        .and_then(|rest| rest.split_once('.'))
        .and_then(|(slot, _)| slot.parse::<usize>().ok())
    else {
        return false;
    };
    let Some(playback) = instrument.sample_playback.get_mut(slot) else {
        return false;
    };
    match super::target_table::sample_slot_field(field) {
        Some("startPct") => value.as_f64().is_some_and(|start| {
            let start = start.round().clamp(0.0, f64::from(SAMPLE_START_MAX_PCT)) as u8;
            std::mem::replace(&mut playback.start_pct, start) != start
        }),
        Some("loop") => value
            .as_str()
            .and_then(|mode| SAMPLE_LOOP_MODES.into_iter().find(|known| *known == mode))
            .is_some_and(|mode| std::mem::replace(&mut playback.loop_mode, mode) != mode),
        _ => false,
    }
}

pub(super) fn apply_instrument_binding_value(
    instrument: &mut super::super::NativeInstrumentSlot,
    field: &str,
    value: Value,
) -> bool {
    if voice_field_kind(field).is_some_and(|kind| kind != instrument.kind) {
        return false;
    }
    match field {
        "noteBehavior" => {
            let Some(value) = value.as_str().and_then(NoteBehavior::from_wire_name) else {
                return false;
            };
            if instrument.note_behavior != value {
                instrument.note_behavior = value;
            } else {
                return false;
            }
        }
        "mixer.route" => {
            let Some(value) = value.as_str().and_then(MixerRoute::from_wire_name) else {
                return false;
            };
            if instrument.route != value {
                instrument.route = value;
            } else {
                return false;
            }
        }
        "synth.osc1.waveform" => {
            let Some(value) = value.as_str().filter(|value| OSC_WAVEFORMS.contains(value)) else {
                return false;
            };
            if synth_string_at(instrument, &["osc1", "waveform"], "saw") != value {
                set_json_path_string(
                    Arc::make_mut(&mut instrument.synth_config),
                    &["osc1", "waveform"],
                    value,
                );
            } else {
                return false;
            }
        }
        "synth.osc2.waveform" => {
            let Some(value) = value.as_str().filter(|value| OSC_WAVEFORMS.contains(value)) else {
                return false;
            };
            if synth_string_at(instrument, &["osc2", "waveform"], "square") != value {
                set_json_path_string(
                    Arc::make_mut(&mut instrument.synth_config),
                    &["osc2", "waveform"],
                    value,
                );
            } else {
                return false;
            }
        }
        "synth.filter.type" => {
            let Some(value) = value.as_str().filter(|value| FILTER_TYPES.contains(value)) else {
                return false;
            };
            if synth_string_at(instrument, &["filter", "type"], "lowpass") != value {
                set_json_path_string(
                    Arc::make_mut(&mut instrument.synth_config),
                    &["filter", "type"],
                    value,
                );
            } else {
                return false;
            }
        }
        "fm.filter.type" | "pluck.filter.type" | "drum.filter.type" | "sample.filter.type" => {
            let Some(value) = value.as_str().filter(|value| FILTER_TYPES.contains(value)) else {
                return false;
            };
            let (config, path): (_, &[&str]) = match field {
                "fm.filter.type" => (
                    Arc::make_mut(&mut instrument.fm_config),
                    &["filter", "type"],
                ),
                "pluck.filter.type" => (
                    Arc::make_mut(&mut instrument.pluck_config),
                    &["filter", "type"],
                ),
                "sample.filter.type" => (Arc::make_mut(&mut instrument.sample_filter), &["type"]),
                _ => (
                    Arc::make_mut(&mut instrument.drum_config),
                    &["filter", "type"],
                ),
            };
            if value_string_at(config, path, "lowpass") == value {
                return false;
            }
            set_json_path_string(config, path, value);
        }
        "fm.ratio" => {
            let Some(value) = value.as_str().filter(|value| FM_RATIOS.contains(value)) else {
                return false;
            };
            if instrument
                .fm_config
                .get("ratio")
                .and_then(Value::as_str)
                .unwrap_or("2")
                != value
            {
                set_json_path_string(Arc::make_mut(&mut instrument.fm_config), &["ratio"], value);
            } else {
                return false;
            }
        }
        "sample.selectedSlot" => {
            let Some(index) = value.as_str().and_then(|value| value.parse::<usize>().ok()) else {
                return false;
            };
            if !(1..=8).contains(&index) {
                return false;
            }
            instrument.selected_sample_slot = index - 1;
        }
        "midi.enabled" => {
            let Some(value) = value.as_bool() else {
                return false;
            };
            instrument.midi_enabled = value;
        }
        "midiDrum.enabled" => {
            let Some(value) = value.as_bool() else {
                return false;
            };
            instrument.midi_drum.settings.enabled = value;
        }
        "drum.followTranspose" | "drum.followPitch" | "drum.velocityLevelsEnabled" => {
            let Some(value) = value.as_bool() else {
                return false;
            };
            Arc::make_mut(&mut instrument.drum_config)[&field["drum.".len()..]] =
                Value::Bool(value);
        }
        "sample.followTranspose" | "sample.followPitch" => {
            let Some(value) = value.as_bool() else {
                return false;
            };
            if field == "sample.followPitch" {
                instrument.sample_follow_pitch = value;
            } else {
                instrument.sample_follow_transpose = value;
            }
        }
        field if field.starts_with("sample.slots.") => {
            return apply_sample_slot_binding_value(instrument, field, &value);
        }
        "sample.velocityLevelsEnabled" => {
            let Some(value) = value.as_bool() else {
                return false;
            };
            instrument.sample_velocity_levels_enabled = value;
        }
        "vibrato.enabled" => {
            let Some(value) = value.as_bool() else {
                return false;
            };
            instrument.vibrato.enabled = value;
        }
        super::super::glide_unison::MODE_FIELD => {
            let Some(value) = value.as_str() else {
                return false;
            };
            instrument.glide_unison.set_mode(value);
        }
        _ => {
            let Some(value) = value.as_f64() else {
                return false;
            };
            if !apply_instrument_numeric_binding_value(instrument, field, value) {
                return false;
            }
        }
    }
    true
}

/// The instrument type a voice field (`fm.ratio`, `sample.slots.0.loop`) belongs to; a mapping
/// left on it after the slot changed type moves nothing.
fn voice_field_kind(field: &str) -> Option<InstrumentType> {
    match field.split_once('.')?.0 {
        "synth" => Some(InstrumentType::Synth),
        "fm" => Some(InstrumentType::Fm),
        "pluck" => Some(InstrumentType::Pluck),
        "drum" => Some(InstrumentType::Drum),
        "sample" => Some(InstrumentType::Sampler),
        "midiDrum" => Some(InstrumentType::MidiDrum),
        _ => None,
    }
}
