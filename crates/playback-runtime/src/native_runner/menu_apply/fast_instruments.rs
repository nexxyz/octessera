use crate::native_runner::InstrumentType;
use crate::protocol::RuntimeAudioCommand;
use platform_core::NoteBehavior;

use super::super::modulation::instrument::set_voice_choice;
use super::super::velocity_shape::{is_velocity_shape_field, set_velocity_shape_field};
use super::super::voice_param_rows::sampler_row;
use super::super::NativeRunner;
use super::fast_values::*;

mod drum;
mod glide_unison;
mod json_voice;
mod vibrato;

impl NativeRunner {
    pub(super) fn apply_instrument_menu_key_fast(&mut self, key: &str) -> Option<bool> {
        let rest = key.strip_prefix("instruments.")?;
        let (index, suffix) = parse_indexed_key(rest)?;
        let number_value = self.menu.number_for_key(key);
        let changed = match suffix {
            "noteBehavior" => self.fast_instrument_note_behavior_key(index, key),
            "bend" => {
                let pct = i16::try_from(number_value?.clamp(-100, 100)).ok()?;
                let instrument = self.instruments.get_mut(index)?;
                instrument.bend_pct = pct;
                self.rebase_and_recompose_modulation_key(key);
                self.queue_slot_bends();
                return Some(true);
            }
            "bendRange" => {
                let range = u8::try_from(
                    number_value?.clamp(0, i32::from(super::super::slot_bend::MAX_BEND_RANGE)),
                )
                .ok()?;
                let instrument = self.instruments.get_mut(index)?;
                if instrument.bend_range != range {
                    instrument.bend_range = range;
                    self.mark_fast_autosave_dirty();
                    self.queue_slot_bends();
                }
                return Some(true);
            }
            suffix if is_velocity_shape_field(suffix) => {
                let value = number_value
                    .map(serde_json::Value::from)
                    .or_else(|| self.menu.value_for_key(key).map(serde_json::Value::from))?;
                let instrument = self.instruments.get_mut(index)?;
                let changed =
                    set_velocity_shape_field(&mut instrument.velocity_shape, suffix, &value);
                if changed {
                    self.rebase_and_recompose_modulation_key(key);
                }
                changed
            }
            "mixer.volume" => self.fast_instrument_volume_key(index, number_value),
            "mixer.pan" => self.fast_instrument_pan_key(index, number_value),
            "synth.amp.gainPct" => self.fast_instrument_synth_key(
                index,
                number_value,
                "synth.amp.gainPct",
                fast_instrument_synth_gain,
            ),
            "fm.ratio" | "fm.filter.type" | "pluck.filter.type" | "drum.filter.type" => {
                return json_voice::apply_json_voice_choice(self, index, key, suffix)
            }
            suffix if suffix.starts_with("fm.") || suffix.starts_with("pluck.") => {
                return json_voice::apply_json_voice_number(self, index, key, suffix)
            }
            suffix if suffix.starts_with("drum.") => {
                return drum::apply_drum_menu_key(self, index, key, suffix)
            }
            suffix if suffix.starts_with("vibrato.") => {
                return Some(vibrato::apply_vibrato_menu_key(self, index, key, suffix))
            }
            suffix if super::super::glide_unison::is_voicing_field(suffix) => {
                return Some(glide_unison::apply_glide_unison_menu_key(
                    self, index, key, suffix,
                ))
            }
            "gateMode" | "gateMs" | "gateNote" | "midiDrum.gateMode" | "midiDrum.gateMs"
            | "midiDrum.gateNote" => return Some(self.fast_note_gate_key(index, key, suffix)),
            suffix if suffix.starts_with("midiDrum.") => {
                return Some(self.fast_midi_drum_key(index, key, suffix))
            }
            suffix if suffix.starts_with("tile.") => {
                return Some(self.fast_pad_stamp_key(index, key, suffix))
            }
            "sample.followTranspose" | "sample.followPitch" => {
                return Some(self.fast_sample_follow_key(index, key, suffix))
            }
            "noteOff" => {
                let cuts = self.menu.value_for_key(key)? == "cut";
                let instrument = self.instruments.get_mut(index)?;
                if instrument.note_off_cuts != cuts {
                    instrument.note_off_cuts = cuts;
                    self.mark_fast_autosave_dirty();
                }
                return Some(true);
            }
            suffix if sampler_row(suffix).is_some() => {
                self.fast_sample_bank_key(index, number_value, suffix)
            }
            suffix
                if super::super::modulation::target_table::sample_slot_field(suffix)
                    .is_some_and(|name| {
                        matches!(
                            name,
                            "startPct" | "loop" | "loopStartPct" | "loopEndPct" | "loopFadeMs"
                        )
                    }) =>
            {
                return Some(self.fast_sample_slot_playback_key(index, key, suffix));
            }
            suffix if suffix.starts_with("sample.") => {
                return Some(self.fast_full_instrument_sample_key(index, key));
            }
            suffix if super::super::synth_scalar_field(suffix).is_some() => {
                self.fast_instrument_synth_number_key(index, number_value, suffix)
            }
            suffix if suffix.starts_with("synth.") => {
                self.fast_full_instrument_synth_key(index, key, suffix)
            }
            suffix if suffix.starts_with("midi.") => {
                self.fast_midi_instrument_key(index, key, suffix)
            }
            _ => return None,
        };
        if changed {
            self.mark_fast_autosave_dirty();
        }
        Some(true)
    }

    fn fast_instrument_note_behavior_key(&mut self, index: usize, key: &str) -> bool {
        let Some(value) = self
            .menu
            .value_for_key(key)
            .and_then(|value| NoteBehavior::from_wire_name(&value))
        else {
            return false;
        };
        let Some(instrument) = self.instruments.get_mut(index) else {
            return false;
        };
        if instrument.note_behavior == value {
            return false;
        }
        instrument.note_behavior = value;
        let sampler = instrument.kind == InstrumentType::Sampler;
        self.show_instruments_rows(&[index]);
        if !self.rebase_and_recompose_modulation_key(key) && sampler {
            self.queue_instrument_slot_config(index);
        }
        true
    }

    /// A Synth row the engine takes only with the whole instrument: a Wave, a filter Type or an
    /// Octave.
    fn fast_full_instrument_synth_key(&mut self, index: usize, key: &str, suffix: &str) -> bool {
        let Some(instrument) = self.instruments.get_mut(index) else {
            return false;
        };
        let changed = if let Some(row) = super::super::synth_numeric_field(suffix) {
            let value = self.menu.number_for_key(key);
            value.is_some_and(|value| store_synth_number(value, instrument, row).is_some())
        } else {
            let value = self.menu.value_for_key(key);
            value.is_some_and(|value| set_voice_choice(instrument, suffix, &value))
        };
        if changed {
            self.commit_full_configuration_runtime_plan();
            self.mark_fast_autosave_dirty();
            self.rebase_and_recompose_modulation_key(key);
        }
        true
    }

    /// A sample slot's Start, Loop, Loop Start, Loop End or Loop Fade reaches the bank as a live
    /// parameter, which the next hits read; sounding ones play on as they started.
    fn fast_sample_slot_playback_key(&mut self, index: usize, key: &str, suffix: &str) -> bool {
        if !self.apply_sampler_menu_key(index, key) {
            return true;
        }
        if key.ends_with(".loop") {
            self.show_instruments_rows(&[index]);
        }
        let value = self.menu.value_for_key(key).map_or_else(
            || self.menu.number_for_key(key).map(serde_json::Value::from),
            |mode| Some(serde_json::Value::from(mode)),
        );
        self.send_edited_sample_slot_playback(index, key, suffix, value);
        true
    }

    /// Yields a held source to an edited slot Start or Loop and sends the bank `value` live,
    /// unless an LFO on it already did.
    pub(in crate::native_runner) fn send_edited_sample_slot_playback(
        &mut self,
        index: usize,
        key: &str,
        suffix: &str,
        value: Option<serde_json::Value>,
    ) {
        if !self.rebase_and_recompose_modulation_key(key) {
            let instrument = self.instruments.get(index);
            let command = value.zip(instrument).and_then(|(value, instrument)| {
                use super::super::modulation::audio::{
                    instrument_modulation_audio_command, sounding_sample_value,
                };
                let value = sounding_sample_value(instrument, suffix, &value);
                instrument_modulation_audio_command(index, suffix, &value)
            });
            if let Some(command) = command {
                self.queue_audio_command(command);
            }
        }
        self.mark_fast_autosave_dirty();
    }

    pub(super) fn fast_full_instrument_sample_key(&mut self, index: usize, key: &str) -> bool {
        let changed = self.apply_sampler_menu_key(index, key);
        if changed {
            if key.ends_with(".velocityLevelsEnabled") {
                self.show_instruments_rows(&[index]);
            }
            if sample_row_is_runtime_only(key) {
                self.rebase_and_recompose_modulation_key(key);
            } else if !self.rebase_and_recompose_modulation_key(key) {
                if !self.queue_instrument_slot_config(index) {
                    self.commit_full_configuration_runtime_plan();
                }
            } else if self.instrument_audio_config(index).is_none() {
                self.commit_full_configuration_runtime_plan();
            }
            self.mark_fast_autosave_dirty();
        }
        true
    }

    fn fast_midi_instrument_key(&mut self, index: usize, key: &str, suffix: &str) -> bool {
        let Some(instrument) = self.instruments.get_mut(index) else {
            return false;
        };
        let number = self.menu.number_for_key(key);
        let changed = match suffix {
            "midi.enabled" => self.menu.value_for_key(key).is_some_and(|value| {
                let enabled = value == "true";
                std::mem::replace(&mut instrument.midi_enabled, enabled) != enabled
            }),
            "midi.channel" => number.is_some_and(|value| {
                let channel = value.clamp(1, 16) as u8;
                std::mem::replace(&mut instrument.midi_channel, channel) != channel
            }),
            "midi.velocity" => number.is_some_and(|value| {
                let velocity = value.clamp(1, 127) as u8;
                std::mem::replace(&mut instrument.midi_velocity, velocity) != velocity
            }),
            _ => false,
        };
        if changed {
            if suffix != "midi.velocity" {
                self.release_instrument_keys(index);
                self.queue_slot_bends();
                self.with_menu_config(|menu, config| menu.show_instrument_label(config, index));
            }
            self.rebase_and_recompose_modulation_key(key);
            self.mark_fast_autosave_dirty();
        }
        true
    }

    pub(super) fn fast_instrument_volume_key(&mut self, index: usize, value: Option<i32>) -> bool {
        let Some(value) = value else {
            return false;
        };
        let key = format!("instruments.{index}.mixer.volume");
        let command_value = {
            let Some(instrument) = self.instruments.get_mut(index) else {
                return false;
            };
            fast_instrument_volume(value, instrument).then(|| f32::from(instrument.volume))
        };
        if command_value.is_some() && !self.rebase_and_recompose_modulation_key(&key) {
            self.queue_audio_command(RuntimeAudioCommand::SetInstrumentMixer {
                instrument_slot: index,
                generation: 0,
                volume_pct: command_value,
                pan_pos: None,
            });
        }
        command_value.is_some()
    }

    pub(in crate::native_runner) fn fast_instrument_pan_key(
        &mut self,
        index: usize,
        value: Option<i32>,
    ) -> bool {
        let Some(value) = value else {
            return false;
        };
        let key = format!("instruments.{index}.mixer.pan");
        let command_value = {
            let Some(instrument) = self.instruments.get_mut(index) else {
                return false;
            };
            fast_instrument_pan(value, instrument).then(|| usize::from(instrument.pan_pos))
        };
        if command_value.is_some() && !self.rebase_and_recompose_modulation_key(&key) {
            self.queue_audio_command(RuntimeAudioCommand::SetInstrumentMixer {
                instrument_slot: index,
                generation: 0,
                volume_pct: None,
                pan_pos: command_value,
            });
        }
        command_value.is_some()
    }

    pub(super) fn fast_instrument_synth_key(
        &mut self,
        index: usize,
        value: Option<i32>,
        path: &'static str,
        apply: fn(i32, &mut super::super::NativeInstrumentSlot) -> Option<f32>,
    ) -> bool {
        let Some(value) = value else {
            return false;
        };
        let Some(audio_value) = (|| {
            let instrument = self.instruments.get_mut(index)?;
            apply(value, instrument)
        })() else {
            return false;
        };
        if !self.rebase_and_recompose_modulation_key(&path_key(index, path)) {
            self.queue_audio_command(RuntimeAudioCommand::SetSynthParam {
                instrument_slot: index,
                generation: 0,
                path: path.into(),
                value: audio_value,
            });
        }
        true
    }

    pub(super) fn fast_instrument_synth_number_key(
        &mut self,
        index: usize,
        value: Option<i32>,
        command_path: &str,
    ) -> bool {
        let (Some(value), Some(row)) = (value, super::super::synth_scalar_field(command_path))
        else {
            return false;
        };
        let Some(audio_value) = (|| {
            let instrument = self.instruments.get_mut(index)?;
            store_synth_number(value, instrument, row)
        })() else {
            return false;
        };
        if !self.rebase_and_recompose_modulation_key(&path_key(index, command_path)) {
            self.queue_audio_command(RuntimeAudioCommand::SetSynthParam {
                instrument_slot: index,
                generation: 0,
                path: command_path.into(),
                value: audio_value,
            });
        }
        true
    }

    /// Stores a Sampler bank row's menu value (`path` is `sample.tuneSemis`) and sends the
    /// engine the stored value unless a modulation recomposes it.
    fn fast_sample_bank_key(&mut self, index: usize, value: Option<i32>, path: &str) -> bool {
        let (Some(value), Some(row)) = (value, sampler_row(path)) else {
            return false;
        };
        let numeric = row.row.numeric();
        let stored = numeric.stored(numeric.clamp(value));
        let Some(instrument) = self.instruments.get_mut(index) else {
            return false;
        };
        if row.get(instrument) == f64::from(stored) {
            return false;
        }
        row.set(instrument, stored);
        if !self.rebase_and_recompose_modulation_key(&path_key(index, path)) {
            self.queue_audio_command(RuntimeAudioCommand::SetSampleBankParam {
                instrument_slot: index,
                generation: 0,
                path: path.into(),
                value: stored as f32,
            });
        }
        true
    }

    /// Sends slot `index` its whole audio config; false when the slot has none.
    pub(in crate::native_runner) fn queue_instrument_slot_config(&mut self, index: usize) -> bool {
        let Some(config) = self.instrument_audio_config(index) else {
            return false;
        };
        self.queue_audio_command(RuntimeAudioCommand::SetInstrumentSlot {
            instrument_slot: index,
            generation: 0,
            config,
        });
        true
    }

    pub(in crate::native_runner) fn queue_audio_command(&mut self, command: RuntimeAudioCommand) {
        self.enqueue_configuration_runtime_plan(
            super::super::ConfigurationRuntimePlan::dynamic_audio_command(command),
        );
    }
}

/// Sampler rows only the runtime reads (which slot the rows edit, Base Vel and the Vel Levels):
/// the engine's bank has no use for them, so an edit sends no audio command.
fn sample_row_is_runtime_only(key: &str) -> bool {
    key.ends_with(".selectedSlot")
        || key.ends_with(".baseVelocity")
        || key.ends_with(".velocityLevelsEnabled")
        || key.contains(".velocityLevels.")
}

fn path_key(index: usize, path: &str) -> String {
    format!("instruments.{index}.{path}")
}
