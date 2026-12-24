use crate::native_menu::{fx_param_row, phase_lock_item, play_fx_param_row, NativeMenuItem};

use super::fx_param_specs::{fx_field_param, fx_param_spec};
use super::fx_timing_params::apply_fx_param_value;
use super::menu_catch_up::StaleRows;
use super::play_fx::config::{play_fx_hidden_timing_row, play_fx_param_key, play_fx_param_specs};
use super::timing_rows::{timing_group, TimingSection};
use super::NativeRunner;

impl NativeRunner {
    /// A mapped timing Mode, note, Phase Lock or Phase row on bus FX slot `slot_index`, stored as
    /// its menu edit stores it, with the rows a Mode or Phase Lock change shows redrawn; true when
    /// it changed. The modulation sends the slot its new value as a live parameter.
    pub(super) fn apply_fx_timing_binding(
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
        let Some(group) = timing_group(TimingSection::Fx, fx_type, param_path) else {
            return false;
        };
        let before = params.clone();
        if !apply_fx_param_value(fx_type, params, param_path, value, bpm) || *params == before {
            return false;
        }
        if group.mode == param_path || group.lock == Some(param_path) {
            self.show_rows(StaleRows::BusSlot {
                bus: bus_index,
                slot: slot_index,
                type_changed: false,
            });
        }
        true
    }

    /// A timing row its Mode hides (or Phase Lock, for a bus LFO's Phase), a bus or master FX row,
    /// a Play FX one or an instrument's Vibrato Rate, built from the stored params so a binding to
    /// it still reads the stored value.
    pub(super) fn hidden_timing_item(&self, key: &str) -> Option<NativeMenuItem> {
        if key.starts_with("play.fx.") {
            return self.hidden_play_fx_timing_item(key);
        }
        if key.starts_with("instruments.") {
            return self.hidden_vibrato_item(key);
        }
        let (prefix, slot_type, params, field) = self.fx_slot_for_key(key)?;
        let group = timing_group(TimingSection::Fx, slot_type, field)?;
        if !group.slot_hides(params, field) {
            return None;
        }
        let prefix = format!("{prefix}.{slot_type}");
        if group.lock == Some(field) {
            return phase_lock_item(&prefix, params, group);
        }
        let spec = fx_param_spec(slot_type, field)?;
        Some(fx_param_row(slot_type, &prefix, params, spec))
    }

    /// A Vibrato rate row its Rate Mode hides (`instruments.0.vibrato.rateHz` in Note mode).
    fn hidden_vibrato_item(&self, key: &str) -> Option<NativeMenuItem> {
        let (voice_key, field) = key.rsplit_once('.')?;
        let index = voice_key
            .strip_prefix("instruments.")?
            .strip_suffix(".vibrato")?
            .parse::<usize>()
            .ok()?;
        let vibrato = &self.instruments.get(index)?.vibrato;
        vibrato
            .hides(field)
            .then(|| crate::native_menu::vibrato_item(voice_key, vibrato, field))?
    }

    /// The slot prefix, type, params and field a bus or master FX slot key names.
    pub(super) fn fx_slot_for_key<'a>(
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
