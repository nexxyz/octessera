use crate::native_menu::{fx_param_row, play_fx_param_row, timing_mode, NativeMenuItem};

use super::fx_param_specs::{fx_field_param, fx_param_spec};
use super::menu_apply::fast_fx_bus::apply_fx_param_value;
use super::play_fx::config::{play_fx_hidden_timing_row, play_fx_param_key, play_fx_param_specs};
use super::timing_rows::{timing_group, TimingSection};
use super::NativeRunner;

impl NativeRunner {
    /// A mapped Time Mode or Time Note on bus delay `slot_index`, stored as its menu edit stores
    /// it, with the rows a mode change shows redrawn; true when it changed. The modulation sends
    /// the delay its new mode or note as a live parameter.
    pub(super) fn apply_delay_timing_binding(
        &mut self,
        bus_index: usize,
        slot_index: usize,
        param_path: &str,
        value: serde_json::Value,
    ) -> bool {
        let bpm = self.note_timed_bpm();
        let Some((fx_type, params)) = self
            .fx_buses
            .get_mut(bus_index)
            .and_then(|bus| bus.slot_mut(slot_index))
        else {
            return false;
        };
        if fx_type != "delay" {
            return false;
        }
        let before = params.clone();
        if !apply_fx_param_value(params, param_path, value, bpm) || *params == before {
            return false;
        }
        if param_path == "timeMode" {
            let params = params.clone();
            self.show_fx_slot_param_rows(bus_index, slot_index, "delay", &params);
        }
        true
    }

    /// A timing row its Mode hides, a bus or master FX row or a Play FX one, built from the
    /// stored params so a binding to it still reads the stored value.
    pub(super) fn hidden_timing_item(&self, key: &str) -> Option<NativeMenuItem> {
        if key.starts_with("play.fx.") {
            return self.hidden_play_fx_timing_item(key);
        }
        let (prefix, slot_type, params, field) = self.fx_slot_for_key(key)?;
        let group = timing_group(TimingSection::Fx, slot_type, field)?;
        if !group.hides(timing_mode(params, group), field) {
            return None;
        }
        let spec = fx_param_spec(slot_type, field)?;
        Some(fx_param_row(
            slot_type,
            &format!("{prefix}.{slot_type}"),
            params,
            spec,
        ))
    }

    /// The slot prefix, type, params and field a bus or master FX slot key names.
    fn fx_slot_for_key<'a>(
        &self,
        key: &'a str,
    ) -> Option<(&'a str, &str, &serde_json::Value, &'a str)> {
        let (prefix, slot_type, params, rest) =
            if let Some(rest) = key.strip_prefix("mixer.master.slots.") {
                let (index, rest) = rest.split_once('.')?;
                let index = index.parse::<usize>().ok()?;
                let slot_type = self.global_fx_slots.get(index)?;
                let params = self.global_fx_params.get(index)?;
                let prefix = &key[..key.len() - rest.len() - 1];
                (prefix, slot_type.as_str(), params, rest)
            } else {
                let rest = key.strip_prefix("mixer.buses.")?;
                let (bus_index, after_bus) = rest.split_once(".slot")?;
                let bus = self.fx_buses.get(bus_index.parse::<usize>().ok()?)?;
                let (slot, rest) = after_bus.split_once('.')?;
                let (slot_type, params) = bus.slot(super::NativeFxBus::slot_index(slot)?)?;
                let prefix = &key[..key.len() - rest.len() - 1];
                (prefix, slot_type.as_str(), params, rest)
            };
        Some((prefix, slot_type, params, fx_field_param(slot_type, rest)?))
    }

    fn hidden_play_fx_timing_item(&self, key: &str) -> Option<NativeMenuItem> {
        let (fx_type, param) = play_fx_param_key(key)?;
        let selected = &self.play_fx_selected;
        let stored = |key: &str| selected.params.get(key).copied();
        if fx_type != selected.fx_type || !play_fx_hidden_timing_row(fx_type, &stored, param) {
            return None;
        }
        let spec = play_fx_param_specs(fx_type)
            .iter()
            .find(|spec| spec.key == param)?;
        Some(play_fx_param_row(fx_type, spec, stored(param)? as i32))
    }
}
