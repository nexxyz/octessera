use crate::protocol::{RunnerMessage, RuntimePlatformEffect};
use std::time::Instant;

use super::algorithm::DueSteps;
use super::{DeviceInput, NativeRunner, RuntimeTransportState, SyncSource};

impl NativeRunner {
    pub(super) fn refresh_modifier_state(&mut self) {
        let was_modifier_held = self.display.ui.fn_held
            || self.display.ui.shift_held
            || self.display.ui.combined_modifier_held;
        self.display.ui.combined_modifier_held = self.display.ui.combined_button_pressed
            || (self.display.ui.fn_button_pressed && self.display.ui.shift_button_pressed);
        self.display.ui.fn_held =
            self.display.ui.fn_button_pressed && !self.display.ui.combined_modifier_held;
        self.display.ui.shift_held =
            self.display.ui.shift_button_pressed && !self.display.ui.combined_modifier_held;
        let modifier_held = self.display.ui.fn_held
            || self.display.ui.shift_held
            || self.display.ui.combined_modifier_held;
        if modifier_held && !was_modifier_held {
            self.display.modifier_hint_started_at = Some(Instant::now());
        } else if !modifier_held {
            self.display.modifier_hint_started_at = None;
        }
    }

    fn mark_modifier_consumed(&mut self) {
        if self.display.ui.fn_held
            || self.display.ui.shift_held
            || self.display.ui.combined_modifier_held
        {
            self.display.modifier_hint_started_at = None;
        }
    }

    fn reconcile_modifier_input(&mut self, input: &DeviceInput) -> bool {
        match input {
            DeviceInput::ButtonShift { pressed } => {
                self.display.ui.shift_button_pressed = pressed.unwrap_or(false);
                self.refresh_modifier_state();
                true
            }
            DeviceInput::ButtonFn { pressed } => {
                self.display.ui.fn_button_pressed = pressed.unwrap_or(false);
                self.refresh_modifier_state();
                true
            }
            DeviceInput::ButtonCombinedModifier { pressed } => {
                self.display.ui.combined_button_pressed = pressed.unwrap_or(false);
                self.refresh_modifier_state();
                true
            }
            _ => false,
        }
    }

    fn ends_held_input(input: &DeviceInput) -> bool {
        match input {
            DeviceInput::GridRelease { .. } => true,
            DeviceInput::ButtonA { pressed }
            | DeviceInput::ButtonS { pressed }
            | DeviceInput::ButtonShift { pressed }
            | DeviceInput::ButtonFn { pressed }
            | DeviceInput::ButtonCombinedModifier { pressed } => *pressed == Some(false),
            _ => false,
        }
    }

    pub(super) fn handle_device_input(
        &mut self,
        input: DeviceInput,
    ) -> Result<Vec<RunnerMessage>, String> {
        let edited_text_key = self.menu.edited_text_key().map(str::to_owned);
        let messages = self.handle_device_input_with_error_mode(input, false);
        self.display.performance_view &= self.shows_performance_view();
        if let Some(key) = edited_text_key {
            if self.menu.edited_text_key() != Some(key.as_str())
                && self.menu.value_for_key(&key).is_some()
            {
                self.apply_or_schedule_menu_key(&key)?;
            }
        }
        messages
    }

    pub(super) fn handle_presented_runtime_error_input(
        &mut self,
        input: DeviceInput,
    ) -> Result<Vec<RunnerMessage>, String> {
        self.handle_device_input_with_error_mode(input, true)
    }

    fn handle_device_input_with_error_mode(
        &mut self,
        input: DeviceInput,
        force_error_presentation: bool,
    ) -> Result<Vec<RunnerMessage>, String> {
        let now = self.display.transients.now();
        self.display.held_inputs.track(&input, now);
        if matches!(input, DeviceInput::EncoderRelease { .. }) {
            self.record_display_interaction();
            return self.messages_without_presentation();
        }
        let is_modifier_input = self.reconcile_modifier_input(&input);
        if self.display.oled_mode == super::NativeOledMode::Splash
            && self.display.oled_splash_text == super::OLED_STARTUP_SPLASH_KEY
        {
            self.advance_oled_sleep_state();
        }
        if self.display.startup_splash_presented
            && self.display.oled_mode == super::NativeOledMode::Splash
            && self.display.oled_splash_text == super::OLED_STARTUP_SPLASH_KEY
        {
            return self.messages_with_forced_snapshot();
        }
        let woke_display = self.record_display_interaction();
        if woke_display {
            if !Self::ends_held_input(&input) {
                return self.messages_with_forced_snapshot();
            }
            self.pending.suppress_snapshot_response = false;
        }
        // A release goes where its press went, so a modal opened over a held tile leaves it to end
        // its note; it consumes a held modifier as any grid release does.
        if let DeviceInput::GridRelease { x, y } = input {
            if grid_tile(x, y).is_some_and(|tile| self.display.ui.grid_held[tile]) {
                let result = self.handle_grid_release_input(x, y);
                self.mark_modifier_consumed();
                return result;
            }
        }
        // A runtime-latched error is drawn over every runner screen, so it takes the input first.
        if force_error_presentation {
            return self.handle_runtime_error_presentation_input(input, true);
        }
        if self.transfer_confirmation().is_some() {
            return self.handle_user_data_transfer_modal_input(input);
        }
        if self.display.runtime_error_presentation.is_some() {
            return self.handle_runtime_error_presentation_input(input, false);
        }
        if self.display.user_data_restore.is_some() {
            return self.handle_user_data_restore_input(input);
        }
        if self.display.confirm_dialog.is_some() {
            return self.handle_confirm_device_input(input);
        }
        if self
            .display
            .setup_portal
            .as_ref()
            .is_some_and(|setup| setup.visible)
        {
            return self.handle_setup_portal_modal_input(input);
        }
        if self
            .display
            .user_data_transfer
            .as_ref()
            .is_some_and(|transfer| transfer.visible)
        {
            return self.handle_user_data_transfer_modal_input(input);
        }
        if self.display.usb_sd_transfer_modal.is_some() {
            return self.handle_usb_sd_transfer_modal_input(input);
        }
        if self.bluetooth.pairing().is_some() {
            return self.handle_bluetooth_pairing_input(input);
        }
        if self.display.system_info_modal.is_some() {
            return self.handle_system_info_modal_input(input);
        }
        if self.display.hardware_test.is_some() {
            return self.handle_hardware_test_input(input);
        }
        if let Some(result) = self.turn_held_tiles(&input) {
            return result;
        }
        if let Some(result) = self.handle_full_screen_signal_input(&input) {
            return result;
        }
        if let Some(result) = self.handle_performance_view_input(&input) {
            return result;
        }
        if self.display.aux_mapping_peek_visible
            && matches!(
                &input,
                DeviceInput::EncoderTurn { id, .. } | DeviceInput::EncoderPress { id }
                    if Self::aux_index(id.as_deref()).is_some()
            )
        {
            return self.messages_with_snapshot();
        }
        let result = match input {
            DeviceInput::GridPress { x, y } => self.handle_grid_press_input(x, y),
            DeviceInput::GridRelease { x, y } => self.handle_grid_release_input(x, y),
            DeviceInput::BehaviorAction(action) => {
                let result = self.trigger_behavior_action_result(action.action_type)?;
                self.messages_with_input_result(result)
            }
            DeviceInput::ButtonS { pressed } => self.handle_button_s_input(pressed),
            DeviceInput::ButtonShift { .. }
            | DeviceInput::ButtonFn { .. }
            | DeviceInput::ButtonCombinedModifier { .. } => self.messages_with_snapshot(),
            DeviceInput::EncoderRelease { .. } => self.messages_without_presentation(),
            DeviceInput::EncoderTurn { delta, id } => {
                if id.as_deref().unwrap_or("main") == "main"
                    && self.display.aux_mapping_peek_visible
                {
                    if delta != 0 {
                        self.turn_help_popup(delta);
                    }
                } else if let Some(index) = Self::aux_index(id.as_deref()) {
                    self.handle_aux_turn(index, delta)?;
                } else if id.as_deref().unwrap_or("main") == "main" && delta != 0 {
                    if self.display.help_popup.is_some() {
                        self.turn_help_popup(delta);
                    } else {
                        self.menu.leave_hidden_row();
                        let editing = self.menu.state.editing;
                        let editing_key = if editing {
                            self.menu.current_key().map(str::to_owned)
                        } else {
                            None
                        };
                        if !editing
                            && self.display.ui.fn_held
                            && !self.display.ui.shift_held
                            && !self.display.ui.combined_modifier_held
                        {
                            if delta > 0 {
                                self.mark_modifier_consumed();
                                return self.handle_single_step_input();
                            }
                        } else {
                            self.reset_menu_scroll();
                            if editing {
                                let coarse = !(self.display.ui.fn_held
                                    || self.display.ui.combined_modifier_held);
                                self.menu.turn_with_precision(delta, coarse);
                            } else {
                                self.menu.turn(delta);
                            }
                        }
                        if let Some(key) = editing_key {
                            self.apply_or_schedule_menu_key(&key)?;
                        }
                    }
                }
                self.messages_with_snapshot()
            }
            DeviceInput::EncoderPress { id } => {
                self.menu.leave_hidden_row();
                self.handle_encoder_press_input(id.as_deref())
            }
            DeviceInput::ButtonA { pressed } => self.handle_button_a_input(pressed),
            DeviceInput::GridAdjust { .. } | DeviceInput::Other => self.messages_with_snapshot(),
        };
        if !is_modifier_input {
            self.mark_modifier_consumed();
        }
        result
    }

    fn handle_confirm_device_input(
        &mut self,
        input: DeviceInput,
    ) -> Result<Vec<RunnerMessage>, String> {
        if self.restart_settings.is_saving() {
            return self.messages_with_snapshot();
        }
        match input {
            DeviceInput::EncoderTurn { delta, id } if id.as_deref().unwrap_or("main") == "main" => {
                self.turn_confirm_dialog(delta);
            }
            DeviceInput::EncoderPress { id } if id.as_deref().unwrap_or("main") == "main" => {
                if let Some((layer_index, action_type)) = self.take_confirmed_behavior_click() {
                    let result =
                        self.trigger_layer_behavior_action_result(layer_index, action_type)?;
                    return self.messages_with_layer_input_result(layer_index, result);
                }
                if let Some(effect) = self.confirm_dialog_selection()? {
                    return self.messages_with_effects(vec![effect]);
                }
            }
            DeviceInput::ButtonA { pressed } if pressed.unwrap_or(true) => {
                if self.restart_settings.is_restart_choice() {
                    self.restart_settings.continue_after_save();
                    self.display.confirm_dialog = None;
                } else if self.restart_settings.is_save_choice() {
                    self.cancel_restart_flow();
                } else {
                    self.display.confirm_dialog = None;
                    self.show_toast("Canceled");
                }
            }
            _ => {}
        }
        self.messages_with_snapshot()
    }

    fn handle_button_s_input(
        &mut self,
        pressed: Option<bool>,
    ) -> Result<Vec<RunnerMessage>, String> {
        if pressed.unwrap_or(true) {
            if self.display.ui.combined_modifier_held {
                return self.messages_with_snapshot();
            } else if self.display.ui.fn_held {
                return self.send_transport_stop();
            } else if let Some(effect) = self.preview_selected_sample()? {
                return self.messages_with_effects(vec![effect]);
            } else if self.display.ui.shift_held
                && self.transport.sync_source == SyncSource::External
            {
                self.transport.pending_resync = true;
            } else if self.display.ui.shift_held {
                return self.send_transport_stop();
            } else if self.transport.transport != RuntimeTransportState::Playing
                && self.playback_start_refused()
            {
                return self.messages_with_snapshot();
            } else {
                let starting = self.transport.transport == RuntimeTransportState::Stopped;
                if starting {
                    self.rewind_keeping_live_keys()?;
                    self.reach_the_downbeat();
                }
                let was_playing = self.transport.transport == RuntimeTransportState::Playing;
                self.transport.transport =
                    if self.transport.transport == RuntimeTransportState::Playing {
                        RuntimeTransportState::Paused
                    } else {
                        RuntimeTransportState::Playing
                    };
                if was_playing && self.transport.transport == RuntimeTransportState::Paused {
                    self.drain_all_but_live_keys();
                    for layer in &mut self.layers {
                        layer.engine.pause_world();
                    }
                } else if !starting {
                    self.transport.tempo_snap_due = true;
                    self.resume_arp_clocks();
                }
                if starting {
                    self.warn_when_no_clock_can_arrive();
                    return self.start_on_the_downbeat();
                }
            }
        }
        self.messages_with_snapshot()
    }

    fn handle_usb_sd_transfer_modal_input(
        &mut self,
        input: DeviceInput,
    ) -> Result<Vec<RunnerMessage>, String> {
        let close_requested = matches!(
            input,
            DeviceInput::EncoderPress { ref id } if id.as_deref().unwrap_or("main") == "main"
        ) || matches!(input, DeviceInput::ButtonA { pressed } if pressed.unwrap_or(true));
        if close_requested {
            self.display.usb_sd_transfer_modal = None;
            return self.messages_with_effects(vec![RuntimePlatformEffect::UsbSdTransferStop]);
        }
        self.messages_with_snapshot()
    }

    fn handle_system_info_modal_input(
        &mut self,
        input: DeviceInput,
    ) -> Result<Vec<RunnerMessage>, String> {
        match input {
            DeviceInput::EncoderTurn { delta, id } if id.as_deref().unwrap_or("main") == "main" => {
                if let Some(modal) = self.display.system_info_modal.as_mut() {
                    modal.turn(delta);
                }
            }
            DeviceInput::EncoderPress { id } if id.as_deref().unwrap_or("main") == "main" => {
                self.display.system_info_modal = None;
            }
            DeviceInput::ButtonA { pressed } if pressed.unwrap_or(true) => {
                self.display.system_info_modal = None;
            }
            _ => {}
        }
        self.messages_with_snapshot()
    }

    fn handle_single_step_input(&mut self) -> Result<Vec<RunnerMessage>, String> {
        if self.transport.transport == RuntimeTransportState::Playing {
            self.show_toast("Pause first");
            return self.messages_with_snapshot();
        }
        let index = self.active_layer_index;
        let clocks = self.transport.layer_clocks[index];
        if self.notes_are_paused(index) {
            self.show_toast(format!("L{} is paused", index + 1));
            return self.messages_with_snapshot();
        }
        let due = DueSteps {
            behavior: !clocks.behavior.paused,
            line: !clocks.line.paused,
        };
        let transpose_offset = self.play_transpose_offset_for_layer(index);
        let mut events = self.take_layer_drain(index);
        let (step, intents) = self.layer_step(index, due, transpose_offset)?;
        self.leave_the_next_step_its_time(index, due);
        events.extend(step);
        self.apply_step_modulation(vec![(index, intents)]);
        let mut messages = self.messages_with_routed_events(events)?;
        messages.extend(self.messages_with_snapshot()?);
        Ok(messages)
    }
}
mod buttons;
mod grid;
use grid::grid_tile;
