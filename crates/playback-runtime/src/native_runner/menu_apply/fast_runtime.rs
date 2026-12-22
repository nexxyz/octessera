use super::super::play_pages::PlayMode;
use super::super::NativeHdmiMode;
use crate::native_menu::{NativeMenuAction, PlatformAction, FADERS_PAGE_KEY};
use crate::protocol::RuntimeAudioCommand;

use super::super::system_scalars::{LED_BRIGHTNESS_PCT, SCREEN_TIMER_SECONDS};
use super::super::{AudioOutputSet, AuxPriority, MidiSendInstruments, NativeRunner};
use super::fast::value_changed;
use realtime_engine::synth::{
    BusIdleThreshold, DspRuntimeConfig, VoiceStealingMode, WorkerWarningThreshold,
};

impl NativeRunner {
    pub(in crate::native_runner) fn apply_runtime_menu_key_fast(
        &mut self,
        key: &str,
    ) -> Option<bool> {
        match key {
            "transport.bpm" => Some(self.fast_bpm_menu_key()),
            "transport.swingA" | "transport.swingB" => Some(self.fast_swing_menu_key(key)),
            "midiSyncMode" => Some(self.fast_sync_source_menu_key()),
            "midiEnabled" => Some(self.fast_midi_active_menu_key()),
            "midi.clockOutEnabled" => Some(self.fast_bool_menu_key(key, |runner, value| {
                bool_changed(&mut runner.midi.clock_out_enabled, value)
            })),
            "midi.respondToStartStop" => Some(self.fast_bool_menu_key(key, |runner, value| {
                bool_changed(&mut runner.midi.respond_to_start_stop, value)
            })),
            "midi.notesIn" => Some(self.fast_bool_menu_key(key, |runner, value| {
                let changed = bool_changed(&mut runner.midi.notes_in, value);
                if changed && !value {
                    runner.release_keyboard_notes(false);
                }
                changed
            })),
            "midi.notesThru" => Some(self.fast_bool_menu_key(key, |runner, value| {
                let changed = bool_changed(&mut runner.midi.notes_thru, value);
                if changed && !value {
                    runner.release_keyboard_notes(true);
                }
                if changed {
                    runner.queue_slot_bends();
                }
                changed
            })),
            "midi.notesInTranspose" => Some(self.fast_bool_menu_key(key, |runner, value| {
                bool_changed(&mut runner.midi.notes_in_transpose, value)
            })),
            "midi.sendInstruments" => Some(self.fast_string_menu_key(key, |runner, value| {
                MidiSendInstruments::from_wire_name(&value).is_some_and(|instruments| {
                    value_changed(&mut runner.midi.send_instruments, instruments)
                })
            })),
            "audioOutputs.usb" | "audioOutputs.hdmi" => Some(self.fast_audio_outputs_menu_key(key)),
            "usb.midiOutEnabled" => Some(self.fast_usb_midi_out_menu_key()),
            "usb.dataRole" => Some(self.fast_usb_data_role_menu_key()),
            "recording.maxMinutes" => Some(self.fast_recording_max_minutes_menu_key()),
            "dsp.workerWarningThreshold" | "dsp.busIdleThreshold" => {
                Some(self.fast_dsp_config_menu_key())
            }
            "hdmi.mode" => Some(self.fast_string_menu_key(key, |runner, value| {
                let Some(mode) = NativeHdmiMode::from_wire_name(&value) else {
                    return false;
                };
                let changed = runner.display.hdmi.mode != mode;
                runner.display.hdmi.mode = mode;
                if changed {
                    let hdmi = &runner.display.hdmi;
                    let cycle_measures = (hdmi.mode == NativeHdmiMode::CycleBehaviors)
                        .then_some(hdmi.cycle_measures);
                    runner.menu.show_hdmi_cycle_row(cycle_measures);
                }
                changed
            })),
            "hdmi.showGridlines" => Some(self.fast_bool_menu_key(key, |runner, value| {
                bool_changed(&mut runner.display.hdmi.show_gridlines, value)
            })),
            "bluetooth.enabled" | "bluetooth.audio" => Some(self.fast_bluetooth_menu_key(key)),
            "wifi.enabled" => Some(self.fast_bool_menu_key(key, |runner, value| {
                let changed = bool_changed(&mut runner.wifi_enabled, value);
                if changed {
                    runner.show_toast(if value {
                        "Wi-Fi on"
                    } else {
                        "Wi-Fi off: no SSH"
                    });
                }
                changed
            })),
            "hdmi.cycleMeasures" => Some(self.fast_number_menu_key(key, |runner, value| {
                value_changed(
                    &mut runner.display.hdmi.cycle_measures,
                    value.clamp(1, 64) as u8,
                )
            })),
            "playMode" => Some(self.fast_play_mode_menu_key()),
            "play.page.mix" => Some(self.fast_play_page_key(PlayMode::Mix)),
            "play.page.pan" => Some(self.fast_play_page_key(PlayMode::Pan)),
            "play.page.route" => Some(self.fast_play_page_key(PlayMode::Route)),
            "play.page.tempo" => Some(self.fast_play_page_key(PlayMode::Tempo)),
            "play.page.lfo" => Some(self.fast_play_page_key(PlayMode::Lfo)),
            FADERS_PAGE_KEY => Some(self.fast_play_page_key(PlayMode::Faders)),
            "play.page.fx" => Some(self.fast_play_page_key(PlayMode::Fx)),
            "play.page.trigger-gate" => Some(self.fast_play_page_key(PlayMode::TriggerGate)),
            "play.page.transpose" => Some(self.fast_play_page_key(PlayMode::Transpose)),
            "play.page.rate" => Some(self.fast_play_page_key(PlayMode::Rate)),
            "play.page.xy" => Some(self.fast_play_page_key(PlayMode::Xy)),
            "algorithmStep" => Some(self.fast_algorithm_step_menu_key()),
            "masterVolume" => Some(self.fast_master_volume_menu_key()),
            "displayBrightness" => Some(self.fast_display_brightness_menu_key()),
            "buttonBrightness" => Some(self.fast_button_brightness_menu_key()),
            "gridBrightness" => Some(self.fast_number_menu_key(key, |runner, value| {
                let value = value.clamp(LED_BRIGHTNESS_PCT.0, LED_BRIGHTNESS_PCT.1) as u8;
                value_changed(&mut runner.display.ui.grid_brightness, value)
            })),
            "numericDisplayMode" => Some(self.fast_string_menu_key(key, |runner, value| {
                value_changed(&mut runner.display.ui.numeric_display_mode, value)
            })),
            "mainFont" => Some(self.fast_string_menu_key(key, |runner, value| {
                value_changed(&mut runner.display.ui.main_font, value.to_lowercase())
            })),
            "smallFont" => Some(self.fast_string_menu_key(key, |runner, value| {
                value_changed(&mut runner.display.ui.small_font, value.to_lowercase())
            })),
            "homeVisual" => Some(self.fast_string_menu_key(key, NativeRunner::set_home_visual)),
            "perfViewOnBack" => Some(self.fast_bool_menu_key(key, |runner, value| {
                bool_changed(&mut runner.display.ui.perf_view_on_back, value)
            })),
            "perfViewAtBoot" => Some(self.fast_bool_menu_key(key, |runner, value| {
                bool_changed(&mut runner.display.ui.perf_view_at_boot, value)
            })),
            "screenSleepSeconds" => Some(self.fast_number_menu_key(key, |runner, value| {
                let value = value.clamp(SCREEN_TIMER_SECONDS.0, SCREEN_TIMER_SECONDS.1) as u16;
                value_changed(&mut runner.display.ui.screen_sleep_seconds, value)
            })),
            "dimTimerSeconds" => Some(self.fast_number_menu_key(key, |runner, value| {
                let value = value.clamp(SCREEN_TIMER_SECONDS.0, SCREEN_TIMER_SECONDS.1) as u16;
                value_changed(&mut runner.display.ui.dim_timer_seconds, value)
            })),
            "ghostTiles" => Some(self.fast_bool_menu_key(key, |runner, value| {
                bool_changed(&mut runner.display.ui.ghost_tiles, value)
            })),
            "auxAutoHints" => Some(self.fast_bool_menu_key(key, |runner, value| {
                bool_changed(&mut runner.display.ui.aux_auto_hints, value)
            })),
            "auxManualHints" => Some(self.fast_bool_menu_key(key, |runner, value| {
                bool_changed(&mut runner.display.ui.aux_manual_hints, value)
            })),
            "auxAutoMapEnabled" => Some(self.fast_bool_menu_key(key, |runner, value| {
                let changed = bool_changed(&mut runner.aux_auto_map_enabled, value);
                if changed {
                    let priority = value.then_some(runner.aux_priority);
                    runner.menu.show_aux_priority_row(priority);
                }
                changed
            })),
            "auxPriority" => Some(self.fast_string_menu_key(key, |runner, value| {
                AuxPriority::from_wire_name(&value.to_lowercase())
                    .is_some_and(|priority| value_changed(&mut runner.aux_priority, priority))
            })),
            "autoSaveDefault" => Some(self.fast_bool_menu_key(key, |runner, value| {
                if !value {
                    runner.forget_shown_save_failure(&crate::RuntimeOperation::StoreSaveDefault);
                }
                let changed = bool_changed(&mut runner.auto_save_default, value);
                if changed && value && runner.config_dirty {
                    runner.mark_fast_autosave_dirty();
                }
                changed
            })),
            "rollingBackups" => Some(self.fast_bool_menu_key(key, |runner, value| {
                bool_changed(&mut runner.rolling_backups, value)
            })),
            "sound.velocityScalePct" => {
                Some(self.fast_sound_number_menu_key(key, |runner, value| {
                    let value = value.clamp(0, 200) as u16;
                    value_changed(&mut runner.global_sound.velocity_scale_pct, value)
                }))
            }
            "sound.velocityCurve" => Some(self.fast_sound_string_menu_key(key)),
            "sound.voiceStealingMode" => Some(self.fast_voice_stealing_mode_menu_key()),
            "play.xy.smoothingMs" => Some(self.fast_xy_smoothing_menu_key()),
            "play.xy.release" => Some(self.fast_xy_release_menu_key()),
            "play.transpose.bendGlideMs" => Some(self.fast_bend_glide_menu_key()),
            "play.xy.invertX" => Some(self.fast_xy_invert_menu_key(true)),
            "play.xy.invertY" => Some(self.fast_xy_invert_menu_key(false)),
            "sound.optimizeFor" => Some(self.fast_audio_optimization_menu_key()),
            _ => None,
        }
    }

    fn fast_bpm_menu_key(&mut self) -> bool {
        let Some(bpm) = self.menu.number_for_key("transport.bpm") else {
            return false;
        };
        if self.set_transport_bpm(f64::from(bpm)) {
            self.rebase_and_recompose_modulation_key("transport.bpm");
            self.mark_fast_autosave_dirty();
        }
        true
    }

    fn fast_swing_menu_key(&mut self, key: &str) -> bool {
        let Some(value) = self.menu.number_for_key(key) else {
            return false;
        };
        if self.set_transport_swing(key, value) {
            self.rebase_and_recompose_modulation_key(key);
            self.mark_fast_autosave_dirty();
        }
        true
    }

    fn fast_sync_source_menu_key(&mut self) -> bool {
        let Some(sync_source) = self.menu.selected_sync_source() else {
            return false;
        };
        if self.transport.sync_source != sync_source {
            self.set_sync_source(sync_source);
            self.retime_note_timed();
            self.mark_system_dirty();
        }
        true
    }

    fn fast_audio_outputs_menu_key(&mut self, key: &str) -> bool {
        let Some(value) = self.menu.value_for_key(key).map(|value| value == "true") else {
            return false;
        };
        let current = self.audio_io.audio_outputs;
        let (usb, hdmi) = match key {
            "audioOutputs.usb" => (value, current.hdmi()),
            _ => (current.usb(), value),
        };
        let Ok(next) = AudioOutputSet::from_flags(current.dac(), usb, hdmi) else {
            self.restore_audio_outputs_menu_values();
            self.show_toast("Keep one audio output on");
            return true;
        };
        if value_changed(&mut self.audio_io.audio_outputs, next) {
            self.mark_system_dirty();
        }
        true
    }

    fn fast_midi_active_menu_key(&mut self) -> bool {
        let Some(value) = self
            .menu
            .value_for_key("midiEnabled")
            .map(|value| value == "true")
        else {
            return false;
        };
        if bool_changed(&mut self.midi.enabled, value) {
            if !value {
                self.drain_all_layer_notes();
                self.release_keyboard_notes(false);
            }
            self.mark_system_dirty();
        }
        true
    }

    pub(super) fn restore_audio_outputs_menu_values(&mut self) {
        self.menu
            .set_bool_value_for_key("audioOutputs.usb", self.audio_io.audio_outputs.usb());
        self.menu
            .set_bool_value_for_key("audioOutputs.hdmi", self.audio_io.audio_outputs.hdmi());
    }

    fn fast_recording_max_minutes_menu_key(&mut self) -> bool {
        let Some(value) = self.menu.number_for_key("recording.maxMinutes") else {
            return false;
        };
        let value = value.clamp(1, 120) as u16;
        if value_changed(&mut self.audio_io.recording_max_minutes, value) {
            self.mark_system_dirty();
        }
        true
    }

    fn fast_dsp_config_menu_key(&mut self) -> bool {
        let Some(worker_warning_threshold) = self
            .menu
            .value_for_key("dsp.workerWarningThreshold")
            .as_deref()
            .and_then(WorkerWarningThreshold::from_id)
        else {
            return false;
        };
        let Some(bus_idle_threshold) = self
            .menu
            .value_for_key("dsp.busIdleThreshold")
            .as_deref()
            .and_then(BusIdleThreshold::from_id)
        else {
            return false;
        };
        let config = DspRuntimeConfig {
            worker_warning_threshold,
            bus_idle_threshold,
        };
        let engine_changed = config.bus_idle_threshold != self.dsp_config.bus_idle_threshold;
        if value_changed(&mut self.dsp_config, config) {
            if engine_changed {
                self.queue_audio_command(RuntimeAudioCommand::SetDspConfig {
                    generation: 0,
                    config,
                });
            }
            self.mark_system_dirty();
        }
        true
    }

    fn fast_display_brightness_menu_key(&mut self) -> bool {
        let Some(value) = self.menu.selected_display_brightness() else {
            return false;
        };
        if value_changed(&mut self.display.ui.display_brightness, value) {
            self.mark_system_dirty();
        }
        true
    }

    fn fast_button_brightness_menu_key(&mut self) -> bool {
        let Some(value) = self.menu.selected_button_brightness() else {
            return false;
        };
        if value_changed(&mut self.display.ui.button_brightness, value) {
            self.mark_system_dirty();
        }
        true
    }

    fn fast_bool_menu_key(
        &mut self,
        key: &str,
        apply: impl FnOnce(&mut Self, bool) -> bool,
    ) -> bool {
        let Some(value) = self.menu.value_for_key(key).map(|value| value == "true") else {
            return false;
        };
        if apply(self, value) {
            self.mark_system_dirty();
        }
        true
    }

    fn fast_number_menu_key(
        &mut self,
        key: &str,
        apply: impl FnOnce(&mut Self, i32) -> bool,
    ) -> bool {
        let Some(value) = self.menu.number_for_key(key) else {
            return false;
        };
        if apply(self, value) {
            self.mark_system_dirty();
        }
        true
    }

    fn fast_string_menu_key(
        &mut self,
        key: &str,
        apply: impl FnOnce(&mut Self, String) -> bool,
    ) -> bool {
        let Some(value) = self.menu.value_for_key(key) else {
            return false;
        };
        if apply(self, value) {
            self.mark_system_dirty();
        }
        true
    }

    fn fast_sound_number_menu_key(
        &mut self,
        key: &str,
        apply: impl FnOnce(&mut Self, i32) -> bool,
    ) -> bool {
        let Some(value) = self.menu.number_for_key(key) else {
            return false;
        };
        if apply(self, value) {
            self.rebase_and_recompose_modulation_key(key);
            self.mark_fast_autosave_dirty();
        }
        true
    }

    fn fast_sound_string_menu_key(&mut self, key: &str) -> bool {
        let Some(value) = self.menu.value_for_key(key) else {
            return false;
        };
        let value = super::super::velocity_curve_from_id(&value);
        if value_changed(&mut self.global_sound.velocity_curve, value) {
            self.rebase_and_recompose_modulation_key(key);
            self.mark_fast_autosave_dirty();
        }
        true
    }

    fn fast_voice_stealing_mode_menu_key(&mut self) -> bool {
        let Some(value) = self.menu.value_for_key("sound.voiceStealingMode") else {
            return false;
        };
        let Some(mode) = VoiceStealingMode::from_wire_name(&value) else {
            return false;
        };
        if mode == VoiceStealingMode::None && self.voice_stealing_mode != mode {
            if !self.menu.state.editing {
                let before = self
                    .pending
                    .system_persistence
                    .edit_initial_value("sound.voiceStealingMode")
                    .and_then(serde_json::Value::as_str)
                    .and_then(VoiceStealingMode::from_wire_name)
                    .unwrap_or(self.voice_stealing_mode);
                self.set_voice_stealing_mode(before);
                if before == VoiceStealingMode::None {
                    return true;
                }
                self.menu
                    .set_enum_value_for_key("sound.voiceStealingMode", before.wire_name());
                self.display.confirm_dialog = self.confirmation_for_action(
                    &NativeMenuAction::PlatformEffect(PlatformAction::PolyphonyNone),
                );
            }
            return true;
        }
        self.set_voice_stealing_mode(mode);
        true
    }

    /// CPU Guard Off, which turns off the load protection, only plays after its dialog; the
    /// dialog closed the row's edit, so System saves here.
    pub(in crate::native_runner) fn set_polyphony_none(&mut self) {
        self.menu.set_enum_value_for_key(
            "sound.voiceStealingMode",
            VoiceStealingMode::None.wire_name(),
        );
        self.set_voice_stealing_mode(VoiceStealingMode::None);
        self.save_system_change();
    }

    fn set_voice_stealing_mode(&mut self, mode: VoiceStealingMode) {
        if value_changed(&mut self.voice_stealing_mode, mode) {
            self.rearm_audio_overload_notice(crate::AudioOverloadRearm::WithEngineChange);
            self.commit_full_configuration_runtime_plan();
            self.mark_system_dirty();
        }
    }

    fn fast_algorithm_step_menu_key(&mut self) -> bool {
        let Some(step_pulses) = self.menu.selected_algorithm_step_pulses() else {
            return false;
        };
        let layer = self.active_layer_index;
        if self.set_layer_step_rate_pulses(layer, step_pulses) {
            self.rebase_and_recompose_modulation_key(&format!("layers.{layer}.algorithmStep"));
            self.mark_fast_autosave_dirty();
        }
        true
    }

    fn fast_master_volume_menu_key(&mut self) -> bool {
        let Some(master_volume) = self.menu.selected_master_volume() else {
            return false;
        };
        if self.display.ui.master_volume != master_volume {
            self.display.ui.master_volume = master_volume;
            self.mark_system_dirty();
            self.queue_audio_command(RuntimeAudioCommand::SetMasterVolume {
                generation: 0,
                volume_pct: f32::from(master_volume),
            });
        }
        true
    }
}

fn bool_changed(target: &mut bool, value: bool) -> bool {
    value_changed(target, value)
}
