use super::super::{
    apply_instrument_numeric_binding_value, set_json_path_string, synth_string_at, value_string_at,
    MixerRoute, Value, FILTER_TYPES, OSC_WAVEFORMS,
};
use crate::native_menu::{SAMPLE_LOOP_MODES, SAMPLE_START_MAX_PCT};
use crate::native_runner::voice_param_rows::FM_RATIOS;
use crate::native_runner::{InstrumentType, NativeRunner};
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
        super::super::vibrato::ENABLED_FIELD
        | super::super::vibrato::PHASE_LOCK_FIELD
        | super::super::vibrato::RATE_MODE_FIELD => {
            if instrument.vibrato.set_switch(field, &value).is_none() {
                return false;
            }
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

/// The instrument type a voice field (`fm.ratio`, `sample.slots.0.loop`, `midi.channel`)
/// belongs to; a mapping left on it after the slot changed type moves nothing.
fn voice_field_kind(field: &str) -> Option<InstrumentType> {
    InstrumentType::from_type_block(field.split_once('.')?.0)
}

impl NativeRunner {
    /// Applies a binding to instrument `index`; one that changes its type or MIDI route releases
    /// its keys, as the menu edit does, a type change through the menu's own path.
    pub(in crate::native_runner) fn apply_instrument_param_binding(
        &mut self,
        index: usize,
        field: &str,
        value: Value,
    ) -> bool {
        if field == "type" {
            let changed = value
                .as_str()
                .and_then(super::super::InstrumentType::from_wire_name)
                .is_some_and(|kind| self.change_instrument_type(index, kind));
            if changed {
                let open_path = self.menu.open_path_rows();
                self.show_instrument_identity_rows(index);
                self.menu.keep_open_path(&open_path);
            }
            return changed;
        }
        if field == "drum.voice" {
            return self.apply_drum_voice_binding(index, &value);
        }
        if field == "sample.selectedSlot" {
            return self.apply_sample_slot_binding(index, &value);
        }
        let bpm = self.note_timed_bpm();
        let Some(instrument) = self.instruments.get_mut(index) else {
            return false;
        };
        let before = instrument.clone();
        let kept_rate = instrument.vibrato.keep_note_rate(field, &value, bpm);
        apply_instrument_binding_value(instrument, field, value);
        let route = |slot: &super::super::NativeInstrumentSlot| {
            (
                slot.kind,
                slot.midi_enabled,
                slot.midi_channel,
                slot.midi_drum.settings.enabled,
                slot.midi_drum.settings.channel,
            )
        };
        let (changed, rerouted) = (*instrument != before, route(instrument) != route(&before));
        let held = !self
            .modulation_process
            .keys_under(&format!("instruments.{index}.vibrato.rateHz"))
            .is_empty();
        if let Some(rate) = kept_rate.filter(|_| !held) {
            self.queue_audio_command(super::super::vibrato::vibrato_audio_command(
                index,
                "vibrato.rateHz",
                rate,
            ));
        }
        let Some(instrument) = self.instruments.get(index) else {
            return false;
        };
        let sampler = instrument.kind == super::super::InstrumentType::Sampler;
        let drum = instrument.kind == super::super::InstrumentType::Drum;
        if rerouted {
            self.release_instrument_keys(index);
            self.with_menu_config(|menu, config| menu.show_instrument_label(config, index));
        }
        if changed {
            match field {
                "noteBehavior" | "mixer.route" | super::super::vibrato::RATE_MODE_FIELD => {
                    self.show_instrument_rows_keeping_cursor(index)
                }
                "sample.velocityLevelsEnabled" if sampler => {
                    self.show_instrument_rows_keeping_cursor(index);
                }
                "drum.velocityLevelsEnabled" if drum => {
                    self.show_instrument_rows_keeping_cursor(index);
                }
                field
                    if sampler
                        && field.starts_with("sample.slots.")
                        && field.ends_with(".loop") =>
                {
                    self.show_instrument_rows_keeping_cursor(index)
                }
                _ => {}
            }
        }
        changed
    }

    /// Selects the Drum voice a mapped Voice row names (`V3: Snare`), as the menu edit does.
    fn apply_drum_voice_binding(&mut self, index: usize, value: &Value) -> bool {
        let voice = value
            .as_str()
            .and_then(|label| label.strip_prefix('V'))
            .and_then(|rest| rest.split(':').next())
            .and_then(|number| number.parse::<usize>().ok())
            .and_then(|number| number.checked_sub(1))
            .filter(|voice| *voice < 8);
        voice.is_some_and(|voice| self.select_drum_voice(index, voice))
    }

    /// Selects the Sample Slot a mapped row or a modulation names (`3`, counted from 1), as the
    /// menu edit does.
    fn apply_sample_slot_binding(&mut self, index: usize, value: &Value) -> bool {
        let number = match value {
            Value::String(text) => text.parse::<f64>().ok(),
            value => value.as_f64(),
        };
        let slot = number
            .filter(|number| number.is_finite())
            .and_then(|number| {
                (number
                    .round()
                    .clamp(1.0, platform_core::SAMPLE_SLOT_COUNT as f64) as usize)
                    .checked_sub(1)
            });
        slot.is_some_and(|slot| self.select_sample_slot(index, slot))
    }
}
