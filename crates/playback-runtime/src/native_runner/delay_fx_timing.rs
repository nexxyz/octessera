use crate::delay_timing::normalized_delay_params;
use crate::native_menu::{delay_time_field, delay_time_row_item, NativeMenuItem};
use crate::protocol::RuntimeAudioCommand;
use realtime_engine::synth::FxParamId;

use super::NativeRunner;

impl NativeRunner {
    /// The delay time row its Time Mode hides (Time in note mode, Time Note in ms mode),
    /// built from the stored params so a binding to it still reads the stored value.
    pub(super) fn hidden_delay_time_item(&self, key: &str) -> Option<NativeMenuItem> {
        let rest = key.strip_prefix("mixer.buses.")?;
        let (bus_index, rest) = rest.split_once(".slot")?;
        let bus = self.fx_buses.get(bus_index.parse::<usize>().ok()?)?;
        let (slot, field) = rest.split_once(".params.")?;
        let (slot_type, params) = bus.slot(super::NativeFxBus::slot_index(slot)?)?;
        let bpm = self.current_menu_bpm();
        let hidden = slot_type == "delay"
            && matches!(field, "timeMs" | "timeNote")
            && delay_time_field(params, bpm) != field;
        hidden.then(|| {
            delay_time_row_item(
                &format!("mixer.buses.{bus_index}.slot{slot}.params"),
                params,
                bpm,
                field,
            )
        })
    }

    pub(super) fn retime_note_mode_bus_delays(&mut self) -> bool {
        self.play_live.bus_delay_bpm = Some(self.play_fx_tempo_bpm());
        let bpm = self.current_menu_bpm();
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
