use super::snapshot::display::{selected_menu_label_overflows, selected_menu_presentation_line};
use super::toast::text::next_toast_scroll_step;
use super::{NativeOledMode, NativeRunner};
use std::time::{Duration, Instant};

const DISPLAY_LINE_WIDTH: usize = 28;
const MODIFIER_HINT_DELAY: Duration = Duration::from_millis(1_000);

impl NativeRunner {
    pub fn next_timed_display_snapshot_deadline(&self) -> Option<Instant> {
        self.next_timed_display_snapshot_deadline_after(None)
    }

    pub fn next_timed_display_snapshot_deadline_after(
        &self,
        last_snapshot_at: Option<Instant>,
    ) -> Option<Instant> {
        if self.display.transients.snapshot_pending() {
            return Some(last_snapshot_at.unwrap_or_else(Instant::now));
        }
        let transient = self.display.transients.next_deadline(last_snapshot_at);
        self.next_display_state_deadline_after(last_snapshot_at)
            .into_iter()
            .chain(transient)
            .chain(self.display.signal.next_step_at())
            .min()
    }

    /// The timed deadlines that change runner state (dim, sleep, splash, toasts, the save
    /// flash, hints, a waiting tile's blink, a stopped external clock, a long toast's next scroll step). Indicator, recording-pulse and animation
    /// steps only change the picture, so a scene capture serves them without a snapshot.
    pub fn next_display_state_deadline_after(
        &self,
        last_snapshot_at: Option<Instant>,
    ) -> Option<Instant> {
        let mut deadline = None;
        let held_until = self.display.held_inputs.counts_until();
        let idle_after = |seconds: u16| {
            let idle = self.display.last_interaction_at + Duration::from_secs(u64::from(seconds));
            held_until.map_or(idle, |held_until| idle.max(held_until))
        };
        if self.display.ui.dim_timer_seconds != 0 {
            deadline = earliest_deadline(
                deadline,
                idle_after(self.display.ui.dim_timer_seconds),
                last_snapshot_at,
            );
        }
        if self.display.ui.screen_sleep_seconds != 0
            && self.display.oled_mode == NativeOledMode::Normal
        {
            deadline = earliest_deadline(
                deadline,
                idle_after(self.display.ui.screen_sleep_seconds),
                None,
            );
        }
        if self.display.oled_mode == NativeOledMode::Splash {
            if let Some(splash_until) = self.display.oled_splash_until {
                deadline = earliest_deadline(deadline, splash_until, last_snapshot_at);
            }
        }
        if let Some(toast_expires_at) = self.display.toast_expires_at {
            deadline = earliest_deadline(deadline, toast_expires_at, last_snapshot_at);
        }
        if let Some(learn) = self.midi_cc_learn {
            deadline = earliest_deadline(deadline, learn.expires_at, last_snapshot_at);
        }
        if let Some(auto_save_flash_until) = self.display.auto_save_flash_until {
            deadline = earliest_deadline(deadline, auto_save_flash_until, last_snapshot_at);
        }
        if self.menu.incoming_bpm.is_some() {
            if let Some(stop) = self.play_live.external_clock.stops_at() {
                deadline = earliest_deadline(deadline, stop, last_snapshot_at);
            }
        }
        if let Some(modifier_hint_deadline) = self.modifier_hint_deadline() {
            if modifier_hint_deadline <= self.display.transients.now() {
                return Some(modifier_hint_deadline);
            }
            deadline = earliest_deadline(deadline, modifier_hint_deadline, last_snapshot_at);
        }
        if let Some(aux_toast_deadline) = self.aux_toast_deadline() {
            deadline = earliest_deadline(deadline, aux_toast_deadline, last_snapshot_at);
        }
        if let Some(turn) = self.display.aux_view_turn.filter(|_| self.shows_aux_view()) {
            deadline = earliest_deadline(deadline, turn.until, last_snapshot_at);
        }
        if self.shows_blinking_tile() {
            let shown = last_snapshot_at.unwrap_or_else(|| self.display.transients.now());
            let turn = self.display.transients.next_blink_after(shown);
            deadline = earliest_deadline(deadline, turn, last_snapshot_at);
        }
        if let Some(step) = self.next_toast_scroll_step_after(last_snapshot_at) {
            deadline = earliest_deadline(deadline, step, last_snapshot_at);
        }
        deadline
    }

    pub fn next_continuous_display_snapshot_deadline(
        &self,
        last_snapshot_attempt_at: Instant,
        tick: Duration,
    ) -> Option<Instant> {
        self.selected_long_row_scrolling_active()
            .then_some(last_snapshot_attempt_at + tick)
    }

    fn modifier_hint_deadline(&self) -> Option<Instant> {
        let now = self.display.transients.now();
        let toast_active = self.display.toast.as_ref().is_some_and(|_| {
            self.display
                .toast_expires_at
                .is_none_or(|expires_at| now < expires_at)
        });
        if !(self.display.ui.fn_held
            || self.display.ui.shift_held
            || self.display.ui.combined_modifier_held)
            || toast_active
            || self.display.help_popup.is_some()
            || self.display.confirm_dialog.is_some()
            || self.grid_assign.is_some()
        {
            return None;
        }
        self.display.modifier_hint_started_at.map(|started| {
            let deadline = started + MODIFIER_HINT_DELAY;
            if deadline <= now {
                now
            } else {
                deadline
            }
        })
    }

    fn aux_toast_deadline(&self) -> Option<Instant> {
        self.pending
            .pending_aux_turn_toast
            .as_ref()
            .and(self.display.aux_turn_toast_cooldown_until)
    }

    /// The first scroll step of a long toast after the last snapshot, so a step that came due
    /// since then stays due until a snapshot shows it.
    fn next_toast_scroll_step_after(&self, last_snapshot_at: Option<Instant>) -> Option<Instant> {
        let toast = self.display.toast.as_ref()?;
        let now = self.display.transients.now();
        if self.toast_holds_at_end()
            || self
                .display
                .toast_expires_at
                .is_some_and(|expires_at| now >= expires_at)
        {
            return None;
        }
        let shown = last_snapshot_at.unwrap_or(now);
        next_toast_scroll_step(
            &toast.message,
            shown.saturating_duration_since(toast.shown_at),
        )
        .map(|step| toast.shown_at + step)
    }

    fn selected_long_row_scrolling_active(&self) -> bool {
        if self.display.user_data_restore.is_some()
            || self
                .display
                .user_data_transfer
                .as_ref()
                .is_some_and(|transfer| transfer.visible)
        {
            return false;
        }
        // A waiting menu shows its changes with the next frame, which is due like a scroll step.
        if self.pending.menu.is_behind() {
            return true;
        }
        if !self.is_canonical_menu_presentation() {
            return false;
        }
        let menu = self.menu.selected_item_snapshot();
        if self.menu.state.editing
            && !menu
                .selected_row
                .and_then(|row| menu.line_keys.get(row))
                .and_then(|key| key.as_deref())
                .is_some_and(crate::native_menu::is_link_instrument_key)
        {
            return false;
        }
        selected_menu_presentation_line(self, &menu)
            .is_some_and(|line| line.chars().count() > DISPLAY_LINE_WIDTH)
            || selected_menu_label_overflows(self, &menu)
    }
}

fn earliest_deadline(
    current: Option<Instant>,
    candidate: Instant,
    last_snapshot_at: Option<Instant>,
) -> Option<Instant> {
    if last_snapshot_at.is_some_and(|last_snapshot_at| candidate <= last_snapshot_at) {
        return current;
    }
    Some(current.map_or(candidate, |deadline| deadline.min(candidate)))
}

#[cfg(test)]
mod tests;
