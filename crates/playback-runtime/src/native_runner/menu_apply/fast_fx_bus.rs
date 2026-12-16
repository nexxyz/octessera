use super::fast_values::parse_indexed_key;
use crate::delay_timing::{normalized_delay_params, note_ms};
use crate::native_menu::{
    fx_bus_slot_children_for_key, slot_group_label, NativeMenuItem, FX_BUSES_LABEL,
};
use crate::protocol::RuntimeAudioCommand;
use serde_json::Value;
use std::collections::BTreeMap;

use super::super::fx_param_specs::fx_field_param;
use super::super::modulation::value::apply_fx_slot_type_value;
use super::super::timing_rows::{
    mode_value, note_label, note_pulses, timing_groups, TimingSection,
};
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
        let back_to_ms = param_path == "timeMode" && mode_value(&value) == Some(0);
        let Some(bus) = self.fx_buses.get_mut(bus_index) else {
            return false;
        };
        let Some((fx_type, params)) = bus.slot_mut(slot_index) else {
            return false;
        };
        let before = params.clone();
        if !apply_fx_param_value(params, param_path, value, bpm) {
            return false;
        }
        if before == *params {
            return true;
        }
        let row_params = matches!(param_path, "timeMode" | "baseMs").then(|| params.clone());
        let fx_type = fx_type.clone();
        let params = audio_params_for_fx(&fx_type, params);
        if let Some(slot_params) = row_params {
            self.show_fx_slot_param_rows(bus_index, slot_index, &fx_type, &slot_params);
        }
        self.mark_fast_autosave_dirty();
        if !self.rebase_and_recompose_modulation_key(key) {
            let live = live_fx_paths(&fx_type, param_path)
                .into_iter()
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
        if back_to_ms {
            self.land_held_values_under(&format!(
                "mixer.buses.{bus_index}.slot{}.delay.timeMs",
                slot_index + 1
            ));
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
        self.show_fx_bus_slot_type(bus_index, slot_index, &previous_name);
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

    /// Shows bus `bus_index`'s slot `slot_index` after its type changed: its title and rows, the
    /// cursor staying on its own row, the bus's name when it differs from `previous_name`, and the
    /// binding pickers.
    pub(in crate::native_runner) fn show_fx_bus_slot_type(
        &mut self,
        bus_index: usize,
        slot_index: usize,
        previous_name: &str,
    ) {
        if self
            .fx_buses
            .get(bus_index)
            .is_some_and(|bus| bus.name != previous_name)
        {
            self.show_fx_bus_name(bus_index);
        }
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

    pub(super) fn show_fx_bus_name(&mut self, bus_index: usize) {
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

    /// A mapped Base moves a Vibrato, Chorus or Flanger Depth row's top as its menu edit does.
    pub(in crate::native_runner) fn show_fx_slot_rows_after_mapped_edit(
        &mut self,
        bus_index: usize,
        slot_index: usize,
    ) {
        let Some((fx_type, params)) = self
            .fx_buses
            .get(bus_index)
            .and_then(|bus| bus.slot(slot_index))
            .map(|(fx_type, params)| (fx_type.clone(), params.clone()))
        else {
            return;
        };
        self.show_fx_slot_param_rows(bus_index, slot_index, &fx_type, &params);
    }

    /// Redraws a slot's rows whose shape follows another row: Time Mode swaps the delay's time
    /// row, and Base sets how far a Vibrato, Chorus or Flanger Depth goes.
    pub(in crate::native_runner) fn show_fx_slot_param_rows(
        &mut self,
        bus_index: usize,
        slot_index: usize,
        fx_type: &str,
        params: &Value,
    ) {
        let slot_prefix = format!("mixer.buses.{bus_index}.slot{}", slot_index + 1);
        let children =
            fx_bus_slot_children_for_key(&slot_prefix, fx_type, params, (bus_index, slot_index));
        self.menu.replace_group_children_containing_direct_key(
            &format!("{slot_prefix}.type"),
            &children,
        );
    }
}

/// The saved params an edit of `param_path` moves and the audio param each goes out as: a note
/// row as its clock pulses, and a Mode row after the fixed rows, so a switch back to them lands
/// on the fixed values.
pub(in crate::native_runner) fn live_fx_paths<'a>(
    fx_type: &str,
    param_path: &'a str,
) -> Vec<(&'a str, &'a str)> {
    for group in timing_groups(TimingSection::Fx, fx_type) {
        if group.mode == param_path {
            return group
                .fixed
                .iter()
                .chain([&group.mode])
                .map(|row| (*row, *row))
                .collect();
        }
        if let Some(pulses) = group.pulses_key(param_path) {
            return vec![(param_path, pulses)];
        }
    }
    vec![(param_path, param_path)]
}

/// Sets `param_path` of an FX slot's `params` to `value` as the menu stores it. A Mode row
/// takes `ms`/`Hz` or `note` (or 0 or 1) and stores 0 or 1; switching a Delay from Note back to
/// ms writes the Time its note plays at `bpm`, the clock's tempo, so the echoes stay where they
/// are.
pub(in crate::native_runner) fn apply_fx_param_value(
    params: &mut Value,
    param_path: &str,
    value: Value,
    bpm: f64,
) -> bool {
    let is_delay_time = matches!(param_path, "timeMs" | "timeNote" | "timeMode");
    if !is_delay_time || !params.is_object() {
        return set_json_leaf(params, param_path, value).is_some();
    }
    let mut next = normalized_delay_params(params);
    let value = match param_path {
        "timeMode" => mode_value(&value),
        _ => value.as_f64().map(|value| value.round() as i64),
    };
    let Some(value) = value else {
        return false;
    };
    let was_note = next["timeMode"] == 1;
    set_json_leaf(&mut next, param_path, Value::from(value));
    if param_path == "timeMode" && was_note && value == 0 {
        let note = next["timeNote"].as_i64().unwrap_or(0);
        set_json_leaf(
            &mut next,
            "timeMs",
            Value::from(note_ms(note_label(note), bpm)),
        );
    }
    *params = normalized_delay_params(&next);
    true
}

/// An FX slot's params as the engine takes them: no Mode row's note row as saved, but the clock
/// pulses it plays.
pub(in crate::native_runner) fn audio_params_for_fx(
    fx_type: &str,
    params: &Value,
) -> BTreeMap<String, Value> {
    let mut audio = value_object_to_map(params);
    for group in timing_groups(TimingSection::Fx, fx_type) {
        for (note, pulses) in group.note.iter().zip(group.pulses) {
            if let Some(index) = audio.remove(*note).and_then(|index| index.as_i64()) {
                audio.insert((*pulses).into(), Value::from(note_pulses(index)));
            }
        }
    }
    audio
}

pub(super) fn set_json_leaf(target: &mut Value, path: &str, value: Value) -> Option<bool> {
    let object = target.as_object_mut()?;
    let changed = object.get(path) != Some(&value);
    if changed {
        object.insert(path.to_string(), value);
    }
    Some(changed)
}

pub(super) fn value_object_to_map(value: &Value) -> BTreeMap<String, Value> {
    value
        .as_object()
        .map(|object| {
            object
                .iter()
                .map(|(key, value)| (key.clone(), value.clone()))
                .collect()
        })
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::{apply_fx_param_value, audio_params_for_fx};
    use serde_json::json;

    #[test]
    fn delay_time_rows_no_longer_switch_time_mode() {
        let mut params = json!({ "timeMode": 0, "timeMs": 250 });
        assert!(apply_fx_param_value(
            &mut params,
            "timeNote",
            json!(7),
            120.0
        ));
        assert_eq!(params["timeMode"], 0);
        assert_eq!(params["timeNote"], 7);
        assert_eq!(params["timeMs"], 250);

        let mut params = json!({ "timeMode": 1, "timeNote": 5, "timeMs": 250 });
        assert!(apply_fx_param_value(
            &mut params,
            "timeMs",
            json!(400),
            120.0
        ));
        assert_eq!(params["timeMode"], 1);
        assert_eq!(params["timeMs"], 400);
    }

    #[test]
    fn a_delay_back_in_ms_keeps_the_time_its_note_played() {
        let mut params = json!({ "timeMode": 1, "timeNote": 7, "timeMs": 100 });
        assert!(apply_fx_param_value(
            &mut params,
            "timeMode",
            json!("ms"),
            90.0
        ));
        assert_eq!(
            params,
            json!({ "timeMode": 0, "timeNote": 7, "timeMs": 667 })
        );
        assert!(apply_fx_param_value(
            &mut params,
            "timeMode",
            json!("note"),
            90.0
        ));
        assert_eq!(params["timeMs"], 667, "switching to note leaves Time alone");
    }

    #[test]
    fn a_delay_sends_its_note_as_clock_pulses() {
        let audio = audio_params_for_fx("delay", &json!({ "timeMode": 1, "timeNote": 7 }));
        assert_eq!(audio.get("timeNote"), None);
        assert_eq!(audio["timePulses"], 24);
        assert_eq!(audio["timeMode"], 1);
    }
}
