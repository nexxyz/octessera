use crate::delay_timing::normalized_delay_params;
use crate::native_menu::{
    delay_time_field, delay_time_row_item, play_fx_param_row, NativeMenuItem,
};
use crate::protocol::RuntimeAudioCommand;
use realtime_engine::synth::FxParamId;

use super::play_fx::config::{play_fx_hidden_timing_row, play_fx_param_key, play_fx_param_specs};

use super::menu_apply::fast_fx_bus::apply_fx_param_value;
use super::NativeRunner;

impl NativeRunner {
    /// A mapped Time Mode or Time Note on bus delay `slot_index`, stored as its menu edit stores
    /// it, with the Time row swapped on a mode change; true when it changed. The modulation sends
    /// the delay its new Time as a live parameter.
    pub(super) fn apply_delay_timing_binding(
        &mut self,
        bus_index: usize,
        slot_index: usize,
        param_path: &str,
        value: serde_json::Value,
    ) -> bool {
        let valid = match (param_path, value.as_str()) {
            ("timeMode", Some(mode)) => matches!(mode, "ms" | "note"),
            ("timeNote", Some(note)) => crate::timing_units::NOTE_UNIT_OPTIONS.contains(&note),
            _ => false,
        };
        let bpm = self.current_menu_bpm();
        let Some((fx_type, params)) = self
            .fx_buses
            .get_mut(bus_index)
            .and_then(|bus| bus.slot_mut(slot_index))
        else {
            return false;
        };
        if !valid || fx_type != "delay" {
            return false;
        }
        let before = params.clone();
        apply_fx_param_value(params, param_path, value, bpm);
        if *params == before {
            return false;
        }
        self.play_live.bus_delay_bpm = None;
        if param_path == "timeMode" {
            let params = params.clone();
            self.show_fx_slot_param_rows(bus_index, slot_index, "delay", &params);
        }
        true
    }

    /// The delay time row its Time Mode hides (Time in note mode, Time Note in ms mode), or the
    /// Play FX rate or time row its Mode hides, built from the stored params so a binding to it
    /// still reads the stored value.
    pub(super) fn hidden_delay_time_item(&self, key: &str) -> Option<NativeMenuItem> {
        if key.starts_with("play.fx.") {
            return self.hidden_play_fx_timing_item(key);
        }
        let rest = key.strip_prefix("mixer.buses.")?;
        let (bus_index, rest) = rest.split_once(".slot")?;
        let bus = self.fx_buses.get(bus_index.parse::<usize>().ok()?)?;
        let (slot, field) = rest.split_once('.')?;
        let (slot_type, params) = bus.slot(super::NativeFxBus::slot_index(slot)?)?;
        let field = super::fx_param_specs::fx_field_param(slot_type, field)?;
        let bpm = self.current_menu_bpm();
        let hidden = slot_type == "delay"
            && matches!(field, "timeMs" | "timeNote")
            && delay_time_field(params, bpm) != field;
        hidden.then(|| {
            delay_time_row_item(
                &format!("mixer.buses.{bus_index}.slot{slot}.delay"),
                params,
                bpm,
                field,
            )
        })
    }

    fn hidden_play_fx_timing_item(&self, key: &str) -> Option<NativeMenuItem> {
        let (fx_type, param) = play_fx_param_key(key)?;
        let selected = &self.play_fx_selected;
        let stored = |key: &str| selected.params.get(key).copied();
        if fx_type != selected.fx_type || !play_fx_hidden_timing_row(&stored, param) {
            return None;
        }
        let spec = play_fx_param_specs(fx_type)
            .iter()
            .find(|spec| spec.key == param)?;
        Some(play_fx_param_row(fx_type, spec, stored(param)? as i32))
    }

    pub(super) fn retime_note_mode_bus_delays(&mut self) -> bool {
        let bpm = self.current_menu_bpm();
        self.play_live.bus_delay_bpm = Some(f64::from(bpm));
        let mut changed = false;
        let mut commands = Vec::new();
        for (bus_index, bus) in self.fx_buses.iter_mut().enumerate() {
            for slot_index in 0..3 {
                let (fx_type, params) = bus.slot_mut(slot_index).expect("three bus FX slots");
                if fx_type != "delay" {
                    continue;
                }
                let normalized = normalized_delay_params(params, bpm);
                if normalized
                    .get("timeMode")
                    .and_then(serde_json::Value::as_str)
                    != Some("note")
                {
                    *params = normalized;
                    continue;
                }
                let before = params.get("timeMs").cloned();
                *params = normalized;
                if params.get("timeMs") != before.as_ref() {
                    changed = true;
                    if let Some(time_ms) = params.get("timeMs").and_then(serde_json::Value::as_f64)
                    {
                        commands.push(RuntimeAudioCommand::SetFxBusParam {
                            bus_index,
                            slot_index,
                            generation: 0,
                            param: FxParamId::TimeMs,
                            value: time_ms as f32,
                        });
                    }
                }
            }
        }
        for command in commands {
            self.queue_audio_command(command);
        }
        changed
    }
}
