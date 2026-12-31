use super::fast_values::parse_indexed_key;
use crate::native_menu::{
    fx_bus_slot_children_for_key, slot_group_label, NativeMenuItem, FX_BUSES_LABEL,
};
use crate::protocol::RuntimeAudioCommand;
use serde_json::Value;

use super::super::fx_param_specs::fx_field_param;
use super::super::fx_timing_params::{apply_fx_param_value, audio_params_for_fx, live_fx_paths};
use super::super::menu_catch_up::StaleRows;
use super::super::modulation::process::fixed_rows_of_mode_key;
use super::super::modulation::value::apply_fx_slot_type_value;
use super::super::offered_choices::row_bounded_by;
use super::super::timing_rows::{mode_value, timing_group, TimingSection};
use super::super::{derive_bus_name, NativeRunner, PAN_POSITION_COUNT};
use crate::native_menu::is_valid_fx_bus_slot_type;

impl NativeRunner {
    pub(super) fn apply_fx_menu_key_fast(&mut self, key: &str) -> Option<bool> {
        if let Some(rest) = key.strip_prefix("mixer.buses.") {
            let (bus_index, rest) = parse_indexed_key(rest)?;
            if rest == "pan" {
                return Some(self.fast_fx_bus_pan_key(bus_index, key));
            }
            if rest == "volume" {
                return Some(self.fast_fx_bus_volume_key(bus_index, key));
            }
            let (slot_name, field) = rest.split_once('.')?;
            let slot_index = match slot_name {
                "slot1" => 0,
                "slot2" => 1,
                "slot3" => 2,
                _ => return Some(false),
            };
            let fx_type = &self.fx_buses.get(bus_index)?.slots[slot_index].fx_type;
            let param_path = fx_field_param(fx_type, field)?.to_string();
            return Some(self.fast_fx_bus_param_key(bus_index, slot_index, &param_path, key));
        }
        if let Some(rest) = key.strip_prefix("mixer.master.slots.") {
            let (slot_index, field) = parse_indexed_key(rest)?;
            let param_path = fx_field_param(self.global_fx_slots.get(slot_index)?, field)?;
            let param_path = param_path.to_string();
            return Some(self.fast_global_fx_param_key(slot_index, &param_path, key));
        }
        None
    }

    fn fast_fx_bus_pan_key(&mut self, bus_index: usize, key: &str) -> bool {
        let Some(value) = self.menu.number_for_key(key) else {
            return false;
        };
        let Some(bus) = self.fx_buses.get_mut(bus_index) else {
            return false;
        };
        let pan_pos = value.clamp(0, i32::from(PAN_POSITION_COUNT - 1)) as u8;
        if bus.pan_pos == pan_pos {
            return true;
        }
        bus.pan_pos = pan_pos;
        self.mark_fast_autosave_dirty();
        if !self.rebase_and_recompose_modulation_key(key) {
            self.queue_audio_command(RuntimeAudioCommand::SetFxBusMixer {
                bus_index,
                generation: 0,
                pan_pos: Some(usize::from(pan_pos)),
                volume_pct: None,
            });
        }
        true
    }

    fn fast_fx_bus_volume_key(&mut self, bus_index: usize, key: &str) -> bool {
        let Some(value) = self.menu.number_for_key(key) else {
            return false;
        };
        self.set_fx_bus_volume(bus_index, value.clamp(0, 100) as u8)
    }

    fn set_fx_bus_volume(&mut self, bus_index: usize, volume_pct: u8) -> bool {
        let key = format!("mixer.buses.{bus_index}.volume");
        let Some(bus) = self.fx_buses.get_mut(bus_index) else {
            return false;
        };
        if bus.volume_pct == volume_pct {
            return true;
        }
        bus.volume_pct = volume_pct;
        self.menu
            .set_number_value_for_key(&key, i32::from(volume_pct));
        self.mark_fast_autosave_dirty();
        if !self.rebase_and_recompose_modulation_key(&key) {
            self.queue_audio_command(RuntimeAudioCommand::SetFxBusMixer {
                bus_index,
                generation: 0,
                pan_pos: None,
                volume_pct: Some(f32::from(volume_pct)),
            });
        }
        true
    }

    fn fast_fx_bus_param_key(
        &mut self,
        bus_index: usize,
        slot_index: usize,
        param_path: &str,
        key: &str,
    ) -> bool {
        let value = self.menu_value_for_audio_param(key);
        self.set_fx_bus_param(bus_index, slot_index, param_path, key, value)
    }

    fn set_fx_bus_param(
        &mut self,
        bus_index: usize,
        slot_index: usize,
        param_path: &str,
        key: &str,
        value: Value,
    ) -> bool {
        let bpm = self.note_timed_bpm();
        let Some(bus) = self.fx_buses.get_mut(bus_index) else {
            return false;
        };
        let Some((fx_type, params)) = bus.slot_mut(slot_index) else {
            return false;
        };
        let group = timing_group(TimingSection::Fx, fx_type, param_path);
        let mode_row = group.filter(|group| group.mode == param_path);
        let lock_row = group.is_some_and(|group| group.lock == Some(param_path));
        let back_to_fixed = mode_row.filter(|_| mode_value(&value) == Some(0));
        let before = params.clone();
        if !apply_fx_param_value(fx_type, params, param_path, value, bpm) {
            return false;
        }
        if before == *params {
            return true;
        }
        let reshapes_rows = mode_row.is_some() || lock_row || param_path == "baseMs";
        let fx_type = fx_type.clone();
        let params = audio_params_for_fx(&fx_type, params);
        if reshapes_rows {
            self.show_fx_slot_param_rows(bus_index, slot_index);
        }
        self.mark_fast_autosave_dirty();
        if !self.rebase_and_recompose_modulation_key(key) {
            let live = live_fx_paths(&fx_type, param_path)
                .map(|(_, audio)| {
                    let param = super::super::modulation::audio::realtime_safe_fx_param_id(audio)?;
                    Some((param, params.get(audio).and_then(Value::as_f64)?))
                })
                .collect::<Option<Vec<_>>>();
            if let Some(live) = live {
                for (param, value) in live {
                    self.queue_audio_command(RuntimeAudioCommand::SetFxBusParam {
                        bus_index,
                        slot_index,
                        generation: 0,
                        param,
                        value: value as f32,
                    });
                }
            } else {
                self.queue_audio_command(RuntimeAudioCommand::SetFxBusSlot {
                    bus_index,
                    slot_index,
                    generation: 0,
                    fx_type,
                    params,
                });
            }
        }
        if back_to_fixed.is_some() {
            for fixed in fixed_rows_of_mode_key(key) {
                self.land_held_values_under(&fixed);
            }
        }
        if let Some(bounded) = row_bounded_by(key) {
            self.land_held_values_under(&bounded);
        }
        true
    }

    pub(super) fn fast_fx_bus_type_key(
        &mut self,
        bus_index: usize,
        slot_index: usize,
        key: &str,
    ) -> bool {
        let Some(next_type) = self.menu.value_for_key(key) else {
            return false;
        };
        let Some(bus) = self.fx_buses.get_mut(bus_index) else {
            return false;
        };
        let previous_name = bus.name.clone();
        let Some(slot) = bus.slots.get_mut(slot_index) else {
            return false;
        };
        let old_type = slot.fx_type.clone();
        let slot = (&mut slot.fx_type, &mut slot.params, &mut slot.memory);
        if !apply_fx_slot_type_value(slot, Value::from(next_type), is_valid_fx_bus_slot_type) {
            return true;
        }
        if bus.auto_name {
            bus.name = derive_bus_name(bus);
        }
        let Some((fx_type, params)) = bus
            .slot(slot_index)
            .map(|(fx_type, params)| (fx_type.clone(), audio_params_for_fx(fx_type, params)))
        else {
            return false;
        };
        let slot_prefix = format!("mixer.buses.{bus_index}.slot{}", slot_index + 1);
        self.show_switched_fx_bus_slot(bus_index, slot_index, &previous_name);
        self.mark_fast_autosave_dirty();
        if !self.rebase_and_recompose_modulation_key(key) {
            self.queue_audio_command(RuntimeAudioCommand::SetFxBusSlot {
                bus_index,
                slot_index,
                generation: 0,
                fx_type,
                params,
            });
        }
        let new_type = self.fx_buses[bus_index].slots[slot_index].fx_type.clone();
        self.finish_type_switch(&format!("{slot_prefix}."), Some(&old_type), Some(new_type));
        true
    }

    /// Shows bus `bus`'s slot `slot` after its type changed, and the bus's name when it differs
    /// from `previous_name`.
    pub(in crate::native_runner) fn show_switched_fx_bus_slot(
        &mut self,
        bus: usize,
        slot: usize,
        previous_name: &str,
    ) {
        if self.fx_buses[bus].name != previous_name {
            self.show_rows(StaleRows::BusName(bus));
        }
        self.show_rows(StaleRows::BusSlot {
            bus,
            slot,
            type_changed: true,
        });
    }

    /// Shows bus `bus_index`'s slot `slot_index` of a new type: its title and rows, the cursor
    /// staying on its own row, and the binding pickers.
    pub(in crate::native_runner) fn show_fx_bus_slot_type(
        &mut self,
        bus_index: usize,
        slot_index: usize,
    ) {
        let Some((fx_type, params)) = self
            .fx_buses
            .get(bus_index)
            .and_then(|bus| bus.slot(slot_index))
        else {
            return;
        };
        let slot_prefix = format!("mixer.buses.{bus_index}.slot{}", slot_index + 1);
        let label = slot_group_label(slot_index + 1, fx_type);
        let children =
            fx_bus_slot_children_for_key(&slot_prefix, fx_type, params, (bus_index, slot_index));
        self.show_fx_slot_rows(&format!("{slot_prefix}.type"), &label, &children);
        self.menu.show_shape_group_bindings(FX_BUSES_LABEL);
    }

    pub(super) fn show_fx_slot_rows(
        &mut self,
        type_key: &str,
        label: &str,
        children: &[NativeMenuItem],
    ) {
        let open_path = self.menu.open_path_rows();
        self.menu
            .replace_group_label_containing_direct_key(type_key, label);
        self.menu
            .replace_group_children_containing_direct_key(type_key, children);
        self.menu.keep_open_path(&open_path);
    }

    pub(in crate::native_runner) fn show_fx_bus_name(&mut self, bus_index: usize) {
        let Some(bus) = self.fx_buses.get(bus_index) else {
            return;
        };
        let name_key = format!("mixer.buses.{bus_index}.name");
        self.menu.replace_group_label_containing_direct_key(
            &name_key,
            &format!("B{}: {}", bus_index + 1, bus.name),
        );
        self.menu.set_text_value_for_key(&name_key, &bus.name);
    }

    pub(super) fn menu_value_for_audio_param(&self, key: &str) -> Value {
        if let Some(number) = self.menu.number_for_key(key) {
            let param = key.rsplit('.').next().unwrap_or(key);
            return super::super::fx_param_codec::display_to_storage(param, f64::from(number));
        }
        self.menu
            .value_for_key(key)
            .map(Value::from)
            .unwrap_or(Value::Null)
    }

    /// Redraws a slot's rows whose shape follows another row: a Mode swaps its fixed and note rows,
    /// Phase Lock shows or hides Phase, and Base sets how far a Vibrato, Chorus or Flanger Depth
    /// goes. The cursor stays on its own row.
    pub(in crate::native_runner) fn show_fx_slot_param_rows(
        &mut self,
        bus_index: usize,
        slot_index: usize,
    ) {
        let Some((fx_type, params)) = self
            .fx_buses
            .get(bus_index)
            .and_then(|bus| bus.slot(slot_index))
        else {
            return;
        };
        let slot_prefix = format!("mixer.buses.{bus_index}.slot{}", slot_index + 1);
        let children =
            fx_bus_slot_children_for_key(&slot_prefix, fx_type, params, (bus_index, slot_index));
        let open_path = self.menu.open_path_rows();
        self.menu.replace_group_children_containing_direct_key(
            &format!("{slot_prefix}.type"),
            &children,
        );
        self.menu.keep_open_path(&open_path);
    }
}
