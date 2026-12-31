pub(crate) use self::audio::is_live_link_lfo_target;
use self::fx::{
    apply_fx_bus_binding_value, apply_global_fx_binding_value, apply_play_fx_binding_value,
};
use self::keys::{
    parse_behavior_setting_key, parse_fx_bus_binding_key, parse_global_fx_binding_key,
    parse_instrument_binding_key, parse_link_binding_key,
};
use self::mapping_settings::mapping_setting_kind;
use self::source::{ModulationAxis, ModulationSourceId, AXIS_SLOT_COUNT};
use self::tile_routing::INTENSITY_LEVELS;
pub(super) use self::tile_routing::{route_tile_events, RoutedMusicalEvents};
use self::value::axis_norm;
use super::fx_param_specs::fx_field_param;
use super::link_fields::apply_link_binding_value;
use super::menu_catch_up::StaleRows;
use super::midi_cc_in::option_hysteresis;
use super::timing_rows::{timing_group, TimingSection};
use super::{NativeParamBinding, NativeRunner, Value};
use platform_core::{TileTriggerIntent, GRID_HEIGHT, GRID_WIDTH};

use super::note_unit_to_pulses;
use std::collections::BTreeMap;

impl NativeRunner {
    pub(super) fn apply_runtime_modulation(
        &mut self,
        intents: &[TileTriggerIntent],
        layer_index: usize,
    ) {
        // X and Y follow the step's last struck event, Intensity its loudest, so an accent wins
        // the step; with none struck, both take its last event.
        let mut struck = None;
        let mut loudest = None;
        for intent in intents.iter().filter(|intent| {
            matches!(
                intent.kind,
                platform_core::TileTriggerKind::Activate | platform_core::TileTriggerKind::Stable
            )
        }) {
            struck = Some(intent);
            loudest = loudest.max(Some(intent.intensity));
        }
        let intent = struck.or_else(|| intents.last());
        let loudest = loudest.or_else(|| intent.map(|intent| intent.intensity));
        let mut moved = false;
        for (axis, coordinate, size) in [
            (ModulationAxis::X, intent.map(|intent| intent.x), GRID_WIDTH),
            (
                ModulationAxis::Y,
                intent.map(|intent| intent.y),
                GRID_HEIGHT,
            ),
            (
                ModulationAxis::Intensity,
                loudest.map(usize::from),
                INTENSITY_LEVELS,
            ),
        ] {
            let position = coordinate.map(|coordinate| axis_norm(coordinate, size, false));
            moved |= self.move_layer_slots(layer_index, axis, position);
        }
        if moved {
            self.apply_moved_sources();
        }
    }

    /// Moves the layer's two slots of `axis` to `position`, 0 to 1; whether a source changed.
    pub(super) fn move_layer_slots(
        &mut self,
        layer_index: usize,
        axis: ModulationAxis,
        position: Option<f32>,
    ) -> bool {
        let Some(layer) = self.layers.get(layer_index) else {
            return false;
        };
        let bindings = layer.param_mods.slots(axis).clone();
        let mut moved = false;
        for (slot, binding) in bindings.into_iter().enumerate() {
            let source = ModulationSourceId::layer_axis(layer_index, axis, slot)
                .expect("validated layer modulation source");
            let Some(binding) = binding else {
                moved |= self.clear_runtime_source_input(source);
                continue;
            };
            let Some(position) = position else {
                continue;
            };
            let normalized = f64::from(if binding.invert {
                1.0 - position
            } else {
                position
            });
            // A wheel can rest between two options, a tile's place cannot.
            let normalized = if axis.wheel().is_some() {
                let held = self.modulation_process.held_normalized(source);
                option_hysteresis(&self.binding_as_offered(&binding), held, normalized)
            } else {
                normalized
            };
            // A manual edit keeps the key until the axis moves to another position.
            if self
                .modulation_process
                .yielded_at(source, &binding.key, normalized)
            {
                continue;
            }
            moved |= self.set_runtime_source_input(source, binding, normalized);
        }
        moved
    }

    /// Lets go of what the layer's two slots of `axis` hold; whether a source changed.
    pub(super) fn clear_layer_slots(&mut self, layer_index: usize, axis: ModulationAxis) -> bool {
        let mut moved = false;
        for slot in 0..AXIS_SLOT_COUNT {
            if let Ok(source) = ModulationSourceId::layer_axis(layer_index, axis, slot) {
                moved |= self.clear_runtime_source_input(source);
            }
        }
        moved
    }

    pub(super) fn apply_moved_sources(&mut self) {
        if let Err(error) = self.process_dirty_modulation_step(true) {
            self.show_modulation_unavailable(&error);
        }
    }

    pub(super) fn apply_param_binding_value(
        &mut self,
        key: &str,
        value: Value,
        behavior_deltas: &mut BTreeMap<usize, Vec<(String, Value)>>,
    ) -> bool {
        match key {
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

    fn apply_routed_param_binding_value(
        &mut self,
        key: &str,
        value: Value,
        behavior_deltas: &mut BTreeMap<usize, Vec<(String, Value)>>,
    ) -> bool {
        if let Some(index) = parse_layer_algorithm_step_binding_key(key) {
            return self.apply_layer_algorithm_step_binding(index, value);
        } else if let Some(index) = super::sound_listening::parse_listen_to_key(key) {
            return value
                .as_str()
                .is_some_and(|name| self.set_listen_to(index, name));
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
                    self.show_switched_fx_bus_slot(index, slot_index, &previous_name);
                    let prefix = format!("mixer.buses.{index}.{slot}.");
                    let new_type = self.fx_buses[index].slots[slot_index].fx_type.clone();
                    self.finish_type_switch(&prefix, old_type.as_deref(), Some(new_type));
                }
            }
            if let Some(slot_index) = slot_index.filter(|_| changed && param == Some("baseMs")) {
                // Base moves a Vibrato, Chorus or Flanger Depth row's top as its menu edit does.
                self.show_rows(StaleRows::BusSlot {
                    bus: index,
                    slot: slot_index,
                    type_changed: false,
                });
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
                self.show_rows(StaleRows::MasterSlot(index));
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
                    self.show_rows(StaleRows::PlayFx);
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
        let Some(layer) = self.layers.get_mut(index) else {
            return false;
        };
        let before = super::link_retarget::LinkRouting::of(layer);
        let link = &mut layer.link;
        let changed = apply_link_binding_value(link, field, value);
        let scanning = link.scan_mode == super::ScanMode::Scanning;
        let custom_arp = link.arp.mode == super::ArpMode::Custom;
        if changed {
            match field {
                "arp.mode" => self.show_rows(StaleRows::Arp(index)),
                "arp.degrees" if custom_arp => self.show_rows(StaleRows::Arp(index)),
                "scanMode" => self.show_rows(StaleRows::Scanning(index)),
                "scanSections" if scanning => self.show_rows(StaleRows::Scanning(index)),
                _ if field.ends_with(".enabled") => self.show_rows(StaleRows::Lanes(index)),
                _ if field.starts_with("delayStamps.") => {
                    self.show_rows(StaleRows::DelayStampLabels(index));
                }
                _ => {}
            }
            self.apply_link_change(index, before);
        }
        changed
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

pub(super) fn param_mod_grid_targets(x: usize, y: usize) -> Vec<(ModulationAxis, usize)> {
    if x == 0 && y == 0 {
        return vec![(ModulationAxis::X, 0), (ModulationAxis::Y, 0)];
    }
    if x == 1 && y == 1 {
        return vec![(ModulationAxis::X, 1), (ModulationAxis::Y, 1)];
    }
    let mut targets = Vec::new();
    if y == 0 || y == 1 {
        targets.push((ModulationAxis::X, y));
    }
    if x == 0 || x == 1 {
        targets.push((ModulationAxis::Y, x));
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
pub(super) mod source;
pub(super) mod target;
pub(super) mod target_table;
pub(super) mod tile_routing;
pub(super) use target_table::instrument_field_target;
pub(super) mod tempo;
pub(in crate::native_runner) mod value;
