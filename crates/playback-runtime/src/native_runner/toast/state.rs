use std::time::{Duration, Instant};

use super::super::{
    NativeOledMode, NativeRunner, NativeToast, PendingNativeToast, AUTO_SAVE_FLASH_MS,
    OLED_STARTUP_SPLASH_KEY,
};
use super::text::{fitted_turn_toast, toast_lifetime};
use crate::oled_frame::TOAST_RECT;

pub(in crate::native_runner) const AUX_TURN_TOAST_HOLD: Duration = Duration::from_millis(1200);

impl NativeRunner {
    pub(in crate::native_runner) fn reset_menu_scroll(&mut self) {
        self.display.menu_scroll_offset = 0;
    }

    pub(in crate::native_runner) fn advance_toast_state(&mut self) {
        let now = std::time::Instant::now();
        self.expire_midi_cc_learn(now);
        if self.display.toast.is_none()
            && self.display.help_popup.is_none()
            && self.display.confirm_dialog.is_none()
            && self.grid_assign.is_none()
            && self
                .display
                .modifier_hint_started_at
                .is_some_and(|started| now.duration_since(started) >= Duration::from_millis(1000))
        {
            let message = if self.display.ui.combined_modifier_held {
                Some("Help: Sh+Fn+Main")
            } else if self.display.ui.fn_held {
                Some("Fn: nav/alt")
            } else if self.active_play_mode == super::super::play_pages::ActivePlayMode::None {
                Some("Sh: assign/edit")
            } else {
                // A Play page turns the param-mod lanes off and gives Shift + grid its own meaning.
                None
            };
            if let Some(message) = message {
                self.show_toast(message);
            }
            self.display.modifier_hint_started_at = None;
        }
        if let (Some(toast), None) = (&self.display.toast, self.display.toast_expires_at) {
            self.display.toast_expires_at =
                Some(now + toast_lifetime(&toast.message, Duration::from_millis(1800)));
        }
        if self
            .display
            .aux_turn_toast_cooldown_until
            .is_some_and(|cooldown_until| now >= cooldown_until)
        {
            self.display.aux_turn_toast_cooldown_until = None;
            if let Some(pending) = self.pending.pending_aux_turn_toast.take() {
                self.show_or_queue_aux_turn_toast(pending.head, pending.value);
            }
        }
        if self
            .toast_shown_until()
            .is_some_and(|expires_at| now >= expires_at)
        {
            self.display.toast = None;
            self.display.toast_expires_at = None;
        }
        self.display.menu_scroll_offset = self.display.menu_scroll_offset.saturating_add(1);
    }

    /// When the visible toast goes: with the sleep or shutdown splash while one is up, since the
    /// toast says what the splash is for, else at its own time.
    pub(in crate::native_runner) fn toast_shown_until(&self) -> Option<Instant> {
        if self.display.oled_mode == NativeOledMode::Splash
            && self.display.oled_splash_text != OLED_STARTUP_SPLASH_KEY
        {
            self.display.oled_splash_until
        } else {
            self.display.toast_expires_at
        }
    }

    /// Whether the visible toast is an Aux turn toast that scrolls once and
    /// then stays at its rightmost position.
    pub(in crate::native_runner) fn toast_holds_at_end(&self) -> bool {
        match (&self.display.toast, &self.display.held_turn_toast) {
            (Some(toast), Some((_, shown_head))) => toast.message.starts_with(shown_head.as_str()),
            _ => false,
        }
    }

    #[cfg(test)]
    pub(in crate::native_runner) fn set_toast_for_test(&mut self, message: &str) {
        self.show_toast(message);
    }

    #[cfg(test)]
    pub(in crate::native_runner) fn age_toast_state_for_test(&mut self, millis: u64) {
        let delta = Duration::from_millis(millis);
        if let Some(toast) = &mut self.display.toast {
            toast.shown_at -= delta;
        }
        if let Some(expires_at) = &mut self.display.toast_expires_at {
            *expires_at -= delta;
        }
        if let Some(cooldown_until) = &mut self.display.aux_turn_toast_cooldown_until {
            *cooldown_until -= delta;
        }
    }

    pub(in crate::native_runner) fn show_toast(&mut self, message: impl Into<String>) {
        let message = message.into();
        self.display.toast_expires_at =
            Some(Instant::now() + toast_lifetime(&message, Duration::from_millis(1800)));
        self.display.toast = Some(NativeToast {
            message,
            shown_at: self.display.transients.now(),
        });
    }

    pub(in crate::native_runner) fn show_saved_patch_feedback(&mut self) {
        self.display.auto_save_flash_serial = self.display.auto_save_flash_serial.wrapping_add(1);
        self.display.auto_save_flash_until =
            Some(Instant::now() + Duration::from_millis(AUTO_SAVE_FLASH_MS));
        self.show_toast("Patch saved");
    }

    pub(in crate::native_runner) fn auto_save_flash_active(&self) -> bool {
        self.display
            .auto_save_flash_until
            .is_some_and(|flash_until| Instant::now() < flash_until)
    }

    #[cfg(test)]
    pub(in crate::native_runner) fn expire_auto_save_flash_for_test(&mut self) {
        self.display.auto_save_flash_until = Some(Instant::now() - Duration::from_millis(1));
    }

    /// Repeated turns of the same Aux target keep the visible toast and only
    /// swap its value; other targets are throttled and start a fresh toast.
    pub(in crate::native_runner) fn show_or_queue_aux_turn_toast(
        &mut self,
        head: String,
        value: String,
    ) {
        let now = Instant::now();
        if self
            .display
            .held_turn_toast
            .as_ref()
            .is_some_and(|(held, _)| *held == head)
            && self.toast_holds_at_end()
        {
            let shown_head = self.display.held_turn_toast.take().map(|(_, shown)| shown);
            let kept = shown_head
                .map(|shown| format!("{shown}{value}"))
                .filter(|message| message.chars().count() <= TOAST_RECT.columns());
            let message = kept.unwrap_or_else(|| fitted_turn_toast(&head, &value));
            if let Some(toast) = &mut self.display.toast {
                toast.message.clone_from(&message);
            }
            self.display.held_turn_toast = Some((head, shown_head_of(message, &value)));
            self.display.toast_expires_at = Some(now + AUX_TURN_TOAST_HOLD);
            self.pending.pending_aux_turn_toast = None;
            return;
        }
        if self
            .display
            .aux_turn_toast_cooldown_until
            .is_some_and(|cooldown_until| now < cooldown_until)
        {
            self.pending.pending_aux_turn_toast = Some(PendingNativeToast { head, value });
            return;
        }
        let message = fitted_turn_toast(&head, &value);
        self.display.toast = Some(NativeToast {
            message: message.clone(),
            shown_at: self.display.transients.now(),
        });
        self.display.toast_expires_at = Some(now + AUX_TURN_TOAST_HOLD);
        self.display.held_turn_toast = Some((head, shown_head_of(message, &value)));
        self.display.aux_turn_toast_cooldown_until = Some(now + Duration::from_millis(500));
        self.pending.pending_aux_turn_toast = None;
    }
}

/// The head a turn toast shows before its value, shortened or not.
fn shown_head_of(mut message: String, value: &str) -> String {
    message.truncate(message.len() - value.len());
    message
}
