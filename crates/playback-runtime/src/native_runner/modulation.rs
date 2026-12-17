pub(crate) use self::audio::is_live_link_lfo_target;
use self::fx::{
    apply_fx_bus_binding_value, apply_global_fx_binding_value, apply_play_fx_binding_value,
};
use self::instrument::apply_instrument_binding_value;
use self::keys::{
    parse_behavior_setting_key, parse_fx_bus_binding_key, parse_global_fx_binding_key,
    parse_instrument_binding_key, parse_link_binding_key,
};
use self::mapping_settings::mapping_setting_kind;
pub(super) use self::sampler::{
    apply_sampler_assignments_for_instruments_routed, shape_routed_velocities, RoutedMusicalEvents,
};
use self::source::{ModulationAxis, ModulationSourceId};
use self::value::axis_norm;
use super::fx_param_specs::fx_field_param;
use super::link_fields::apply_link_binding_value;
use super::timing_rows::{timing_group, TimingSection};
use super::{NativeParamBinding, NativeRunner, Value, GRID_HEIGHT, GRID_WIDTH};
use platform_core::TileTriggerIntent;

use super::note_unit_to_pulses;
use std::collections::BTreeMap;

impl NativeRunner {
    pub(super) fn apply_runtime_modulation(
        &mut self,
        intents: &[TileTriggerIntent],
        layer_index: usize,
    ) {
        let mut source_changed = false;
        let intent = intents
            .iter()
            .rev()
            .find(|intent| {
                matches!(
                    intent.kind,
                    platform_core::TileTriggerKind::Activate
                        | platform_core::TileTriggerKind::Stable
                )
            })
            .or_else(|| intents.last());
        if let Some(param_mods) = self
            .layers
            .get(layer_index)
            .map(|layer| layer.param_mods.clone())
        {
            for (axis, bindings, size, coordinate) in [
                (
                    ModulationAxis::X,
                    param_mods.x,
                    GRID_WIDTH,
                    intent.map(|value| value.x),
                ),
                (
                    ModulationAxis::Y,
                    param_mods.y,
                    GRID_HEIGHT,
                    intent.map(|value| value.y),
                ),
            ] {
                for (slot, binding) in bindings.into_iter().enumerate() {
                    let source = ModulationSourceId::layer_axis(layer_index, axis, slot)
                        .expect("validated layer modulation source");
                    let Some(binding) = binding else {
                        source_changed |= self.clear_runtime_source_input(source);
                        continue;
                    };
                    let Some(coordinate) = coordinate else {
                        continue;
                    };
                    let normalized = f64::from(axis_norm(coordinate, size, binding.invert));
                    // A manual edit keeps the key until the axis moves to another coordinate.
                    if self
                        .modulation_process
                        .yielded_at(source, &binding.key, normalized)
                    {
                        continue;
                    }
                    source_changed |=
                        self.set_runtime_source_input(source, binding.clone(), normalized);
                }
            }
        }
        if source_changed {
            if let Err(error) = self.process_dirty_modulation_step(true) {
                self.show_modulation_unavailable(&error);
            }
        }
    }

    pub(super) fn apply_param_binding_value(
        &mut self,
        key: &str,
        value: Value,
        behavior_deltas: &mut BTreeMap<usize, Vec<(String, Value)>>,
    ) -> bool {
        match key {
            "sound.velocityScalePct" => self.apply_velocity_scale_binding(value),
            "randomSeed" => value
                .as_f64()
                .is_some_and(|seed| self.set_random_seed(seed.round() as i32)),
            "transport.bpm" | "transport.swingA" | "transport.swingB" => {
                self.apply_tempo_binding(key, value)
            }
            _ if mapping_setting_kind(key).is_some() => {
                self.apply_mapping_setting(key, value).unwrap_or(false)
            }
            _ => self.apply_routed_param_binding_value(key, value, behavior_deltas),
        }
    }

    fn apply_velocity_scale_binding(&mut self, value: Value) -> bool {
        if let Some(value) = value.as_f64() {
            let value = value.round().clamp(0.0, 200.0) as u16;
            if self.global_sound.velocity_scale_pct != value {
                self.global_sound.velocity_scale_pct = value;
                return true;
            }
        }
        false
    }

    fn apply_routed_param_binding_value(
        &mut self,
        key: &str,
        value: Value,
        behavior_deltas: &mut BTreeMap<usize, Vec<(String, Value)>>,
    ) -> bool {
        if let Some(index) = parse_layer_algorithm_step_binding_key(key) {
            return self.apply_layer_algorithm_step_binding(index, value);
        } else if let Some((index, behavior_id, field)) = parse_behavior_setting_key(key) {
            if self
                .layers
                .get(index)
                .map(|layer| layer.behavior_id.as_str())
                != Some(behavior_id)
            {
                return false;
            }
            behavior_deltas
                .entry(index)
                .or_default()
                .push((field.into(), value));
            return true;
        } else if let Some((index, field)) = parse_link_binding_key(key) {
            return self.apply_link_param_binding(index, &field, value);
        } else if let Some((index, field)) = parse_instrument_binding_key(key) {
            return self.apply_instrument_param_binding(index, field, value);
        } else if let Some((index, slot, field)) = parse_fx_bus_binding_key(key) {
            let slot_index = slot
                .strip_prefix("slot")
                .and_then(super::NativeFxBus::slot_index);
            let Some(bus) = self.fx_buses.get_mut(index) else {
                return false;
            };
            let slot_type = slot_index
                .and_then(|slot| bus.slots.get(slot))
                .map(|slot| slot.fx_type.as_str());
            let param = slot_type.and_then(|kind| fx_field_param(kind, field));
            let timing_switch = slot_type.zip(param).is_some_and(|(kind, param)| {
                timing_group(TimingSection::Fx, kind, param)
                    .is_some_and(|group| !group.fixed.contains(&param))
            });
            if let (Some(slot_index), Some(param), true) = (slot_index, param, timing_switch) {
                return self.apply_fx_timing_binding(index, slot_index, param, value);
            }
            let previous =
                (field == "type").then(|| (bus.name.clone(), slot_type.map(String::from)));
            let changed = apply_fx_bus_binding_value(bus, slot, field, value);
            if let (Some(slot_index), Some((previous_name, old_type))) = (slot_index, previous) {
                if changed {
                    self.show_fx_bus_slot_type(index, slot_index, &previous_name);
                    let prefix = format!("mixer.buses.{index}.{slot}.");
                    let new_type = self.fx_buses[index].slots[slot_index].fx_type.clone();
                    self.finish_type_switch(&prefix, old_type.as_deref(), Some(new_type));
                }
            }
            if let Some(slot_index) = slot_index.filter(|_| changed && param == Some("baseMs")) {
                self.show_fx_slot_rows_after_mapped_edit(index, slot_index);
            }
            return changed;
        } else if let Some((index, field)) = parse_global_fx_binding_key(key) {
            let old_type = (field == "type")
                .then(|| self.global_fx_slots.get(index).cloned())
                .flatten();
            let changed = apply_global_fx_binding_value(
                (
                    &mut self.global_fx_slots,
                    &mut self.global_fx_params,
                    &mut self.global_fx_memory,
                ),
                index,
                field,
                value,
            );
            if changed && field == "type" {
                self.show_global_fx_slot_type(index);
                let new_type = self.global_fx_slots.get(index).cloned();
                let prefix = format!("mixer.master.slots.{index}.");
                self.finish_type_switch(&prefix, old_type.as_deref(), new_type);
            }
            return changed;
        } else if let Some(field) = key.strip_prefix("play.fx.") {
            let old_type = (field == "type").then(|| self.play_fx_selected.fx_type.clone());
            let param = super::play_fx::config::play_fx_param_key(key).map(|(_, param)| param);
            let was = param.and_then(|param| self.play_fx_selected.params.get(param).copied());
            let selected = (&mut self.play_fx_selected, &mut self.play_fx_memory);
            if apply_play_fx_binding_value(selected, field, value) {
                if let Some(param) = param {
                    self.play_fx_param_changed(param, was);
                } else if field == "type" {
                    self.with_menu_config(|menu, config| menu.show_play_fx_rows(config));
                    let new_type = self.play_fx_selected.fx_type.clone();
                    self.finish_type_switch("play.fx.", old_type.as_deref(), Some(new_type));
                }
                return true;
            }
        }
        false
    }

    fn apply_layer_algorithm_step_binding(&mut self, index: usize, value: Value) -> bool {
        if self
            .layers
            .get(index)
            .map(|layer| layer.behavior_id.as_str())
            == Some("none")
        {
            return false;
        }
        let Some(value) = value.as_str() else {
            return false;
        };
        self.set_layer_step_rate_pulses(index, note_unit_to_pulses(value))
    }

    fn apply_link_param_binding(&mut self, index: usize, field: &str, value: Value) -> bool {
        let Some(link) = self.layers.get_mut(index).map(|layer| &mut layer.link) else {
            return false;
        };
        let before = super::link_retarget::LinkRouting::of(link);
        let steps_off_before = [link.x.pitch_steps == 0, link.y.pitch_steps == 0];
        let changed = apply_link_binding_value(link, field, value);
        if changed {
            if [link.x.pitch_steps == 0, link.y.pitch_steps == 0] != steps_off_before {
                self.menu.show_note_mapping_rows(index, link);
            }
            if field == "arp.mode" {
                self.menu.show_link_arp_rows(index, &link.arp);
            }
            if field == "scanMode" {
                self.menu.show_link_scanning_rows(index, link);
            }
            if (field.starts_with("x.") || field.starts_with("y.")) && field.ends_with(".enabled") {
                self.menu.show_link_axis_rows(index, link);
            }
            self.apply_link_change(index, before);
            if field.starts_with("delayStamps.") {
                self.show_delay_stamp_values(index);
            }
        }
        changed
    }

    /// Applies a binding to instrument `index`; one that changes its type or MIDI route releases
    /// its keys, as the menu edit does, a type change through the menu's own path.
    fn apply_instrument_param_binding(&mut self, index: usize, field: &str, value: Value) -> bool {
        if field == "type" {
            let changed = value
                .as_str()
                .and_then(super::InstrumentType::from_wire_name)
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
        let route = |slot: &super::NativeInstrumentSlot| {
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
            self.queue_audio_command(super::vibrato::vibrato_audio_command(
                index,
                "vibrato.rateHz",
                rate,
            ));
        }
        let Some(instrument) = self.instruments.get(index) else {
            return false;
        };
        let sampler = instrument.kind == super::InstrumentType::Sampler;
        let drum = instrument.kind == super::InstrumentType::Drum;
        if rerouted {
            self.release_instrument_keys(index);
            self.with_menu_config(|menu, config| menu.show_instrument_label(config, index));
        }
        if changed {
            match field {
                "noteBehavior" | "mixer.route" | super::vibrato::RATE_MODE_FIELD => {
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
        number.is_some_and(|number| {
            let slot = number
                .round()
                .clamp(1.0, platform_core::SAMPLE_SLOT_COUNT as f64)
                as usize;
            self.select_sample_slot(index, slot - 1)
        })
    }

    pub(super) fn reset_global_lfo_phases(&mut self) {
        for lfo in &mut self.link_lfos {
            lfo.phase_pulses = 0;
        }
        self.reset_lfo_sub_pulses();
    }
}

pub(super) fn parse_layer_algorithm_step_binding_key(key: &str) -> Option<usize> {
    let rest = key.strip_prefix("layers.")?;
    let (index, field) = rest.split_once('.')?;
    (field == "algorithmStep")
        .then(|| index.parse().ok())
        .flatten()
}

pub(super) fn param_mod_grid_targets(x: usize, y: usize) -> Vec<(&'static str, usize)> {
    if x == 0 && y == 0 {
        return vec![("x", 0), ("y", 0)];
    }
    if x == 1 && y == 1 {
        return vec![("x", 1), ("y", 1)];
    }
    let mut targets = Vec::new();
    if y == 0 || y == 1 {
        targets.push(("x", y));
    }
    if x == 0 || x == 1 {
        targets.push(("y", x));
    }
    targets
}

pub(super) fn param_mod_next_toggle_mode(
    current: Option<&NativeParamBinding>,
    key: &str,
) -> &'static str {
    if current.map(|binding| binding.key.as_str()) != Some(key) {
        return "regular";
    }
    if current.map(|binding| binding.invert).unwrap_or(false) {
        "clear"
    } else {
        "invert"
    }
}

pub(super) mod assignment_validation;
pub(super) mod audio;
mod fx;
mod instrument;
pub(super) mod instrument_numeric;
pub(super) mod keys;
pub(super) mod mapping_settings;
pub(super) mod process;
mod process_application;
pub(super) mod process_audio;
mod process_sources;
mod process_transient;
pub(super) mod process_values;
pub(super) mod sampler;
pub(super) mod source;
pub(super) mod target;
pub(super) mod target_table;
pub(super) use target_table::instrument_field_target;
pub(super) mod tempo;
pub(in crate::native_runner) mod value;
