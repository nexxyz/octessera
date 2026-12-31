use super::{HdmiScene, PresentationScene};
use crate::native_runner::snapshot::audio_settings::audio_payload;
use crate::native_runner::{
    json, RuntimeTransportState, SyncSource, Value, GRID_HEIGHT, GRID_WIDTH,
};
use crate::oled_frame::{OledPresentationMetrics, OledSaveFlash};
use crate::protocol::RunnerMessage;

impl PresentationScene {
    /// The snapshot message: the scene as JSON, and its OLED side for the runtime to draw.
    pub(in crate::native_runner) fn into_message(self) -> RunnerMessage {
        let oled = self.oled_presentation_input(OledPresentationMetrics::default(), None);
        RunnerMessage::Snapshot {
            oled: Some(Box::new(oled)),
            snapshot: self.into_snapshot(),
        }
    }

    pub fn into_snapshot(self) -> Value {
        let recording_pulse_dim = self.recording_pulse_dim();
        let hdmi = self.hdmi.into_snapshot(&self.led_rgb, &self.active_tiles);
        let display = self.display;
        let bar_values = display
            .bar_values
            .into_iter()
            .map(|bar| {
                bar.map(|bar| {
                    json!({
                        "frac": f32::from(bar.frac_pct) / 100.0,
                        "style": bar.style,
                    })
                })
                .unwrap_or(Value::Null)
            })
            .collect::<Vec<_>>();
        let ui = self.ui;
        let transport = self.transport;
        let [back, space, shift, function] = self.neo_key_colors;
        let mut snapshot = json!({
            "display": {
                "page": self.behavior_id,
                "bodyLayout": display.body_layout,
                "title": display.title,
                "titleColor": self.title_color,
                "lines": display.lines,
                "colors": display.colors,
                "barValues": bar_values,
                "rows": display.rows,
                "scrollOffset": display.scroll.as_ref().map(|scroll| scroll.scroll_offset),
                "totalRows": display.scroll.as_ref().map(|scroll| scroll.total_rows),
                "visibleRows": display.scroll.as_ref().map(|scroll| scroll.visible_rows),
                "toast": self.toast,
                "off": self.off,
                "splash": self.splash,
                "editing": self.editing,
                "signal": self.signal,
                "titleRight": self.title_right,
                "auxView": self.aux_view
            },
            "leds": {"width": GRID_WIDTH, "height": GRID_HEIGHT, "rgb": self.led_rgb, "active": self.active_tiles},
            "hdmi": hdmi,
            "transport": {
                "playing": transport.transport == RuntimeTransportState::Playing,
                "bpm": transport.bpm, "swingA": transport.swing_a, "swingB": transport.swing_b,
                "tick": self.tick, "ppqnPulse": transport.current_ppqn_pulse
            },
            "activeBehavior": self.behavior_id,
            "playMode": self.play_mode,
            "activePlayMode": self.active_play_mode,
            "gridInteraction": if self.momentary_grid { "momentary" } else { "paint" },
            "settings": {
                "displayBrightness": ui.display_brightness, "gridBrightness": ui.grid_brightness,
                "buttonBrightness": ui.button_brightness, "masterVolume": ui.master_volume,
                "sound": {
                    "voiceStealingMode": self.voice_stealing_mode
                },
                "ghostTiles": ui.ghost_tiles,
                "auxAutoHints": ui.aux_auto_hints,
                "auxManualHints": ui.aux_manual_hints,
                "numericDisplayMode": ui.numeric_display_mode,
                "mainFont": ui.main_font,
                "smallFont": ui.small_font,
                "dimTimerSeconds": ui.dim_timer_seconds,
                "screenSleepSeconds": ui.screen_sleep_seconds,
                "ledsDimmed": self.leds_dimmed,
                "auxAutoMapEnabled": self.aux_auto_map_enabled,
                "auxPriority": self.aux_priority,
                "audioConfigRevision": self.audio_config_revision,
                "autoSaveFlash": match self.save_flash {
                    OledSaveFlash::Failing => "failing",
                    OledSaveFlash::Flash => "flash",
                    _ => "none",
                },
                "autoSaveFlashSerial": self.auto_save_flash_serial,
                "cpuWarnPercent": self.cpu_warn_percent,
                "transport": {"bpm": transport.bpm, "swingA": transport.swing_a, "swingB": transport.swing_b},
                "fnHeld": ui.fn_held, "combinedModifierHeld": ui.combined_modifier_held,
                "midi": {
                    "enabled": self.midi_enabled,
                    "outId": self.selected_midi_output_id,
                    "inId": self.selected_midi_input_id,
                    "outputs": self.midi_outputs,
                    "inputs": self.midi_inputs,
                    "status": self.midi_status,
                    "syncMode": match transport.sync_source {
                        SyncSource::Internal => "internal", SyncSource::External => "external"
                    },
                    "clockOutEnabled": self.midi_clock_out_enabled,
                    "respondToStartStop": self.midi_respond_to_start_stop
                }
            },
            "selectedRow": display.selected_row,
            "voiceStealingMode": self.voice_stealing_mode,
            "neoKeyLeds": {"back": back, "space": space, "shift": shift, "fn": function},
            "eventDotLevel": self.transient.event_dot_level,
            "changeQueued": self.change_queued,
            "transportIcon": match transport.transport {
                RuntimeTransportState::Playing => "play",
                RuntimeTransportState::Paused => "pause",
                RuntimeTransportState::Stopped => "stop",
            },
            "transportFlash": self.transient.transport_flash.as_str(),
            "auxHints": self.aux_hints,
            "auxShiftLayer": ui.shift_held || ui.combined_modifier_held,
            "recordingActive": self.transient.recording_active,
            "recordingPulseDim": recording_pulse_dim,
            "oledAnimation": (!self.animation.is_empty()).then_some(&self.animation)
        });
        if let Some(audio) = self.audio {
            let Some(settings) = snapshot.get_mut("settings").and_then(Value::as_object_mut) else {
                unreachable!("scene settings are an object");
            };
            let Value::Object(payload) =
                audio_payload(&audio.instruments, &audio.buses, &audio.global_fx)
            else {
                unreachable!("audio snapshot payload is an object");
            };
            settings.extend(payload);
        }
        snapshot["settings"]["shiftHeld"] = json!(ui.shift_held);
        snapshot
    }
}

impl HdmiScene {
    fn into_snapshot(self, live_rgb: &[u8], live_active: &[bool]) -> Value {
        let (rgb, active) = self.grid.into_frame(live_rgb, live_active);
        json!({
            "mode": self.mode.wire_name(),
            "showGridlines": self.show_gridlines,
            "cycleMeasures": self.cycle_measures,
            "sourceLayerIndex": self.source_layer_index,
            "sourceBehaviorId": self.source_behavior_id,
            "grid": {"width": GRID_WIDTH, "height": GRID_HEIGHT, "rgb": rgb, "active": active}
        })
    }
}
