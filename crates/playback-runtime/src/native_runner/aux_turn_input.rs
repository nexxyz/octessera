use super::toast::text::bank_head;
use super::NativeRunner;
use crate::native_menu::format_values::format_display_value;
use crate::native_menu::{NativeMenuItem, NativeMenuValue};

impl NativeRunner {
    pub(super) fn handle_aux_turn(&mut self, index: usize, delta: i8) -> Result<(), String> {
        if delta == 0 {
            return Ok(());
        }
        let shifted = self.display.ui.shift_held || self.display.ui.combined_modifier_held;
        let binding = self.effective_aux_slot(index);
        let Some(turn) = binding.turn else {
            let head = bank_head(shifted, &format!("Trn-{}", index + 1));
            self.show_toast(format!("{head}: No binding"));
            return Ok(());
        };
        let coarse = !(self.display.ui.fn_held || self.display.ui.combined_modifier_held);
        match self.turn_bound_key(&turn.key, &turn.label, delta, coarse) {
            Ok((_, BoundEdit::Refused)) => {}
            Ok((_, BoundEdit::Shown(_))) if self.shows_aux_view() => {
                self.mark_aux_view_turn(index, shifted);
            }
            Ok((_, BoundEdit::Shown(value))) => {
                let target = self.aux_turn_target_label(&turn);
                self.show_or_queue_aux_turn_toast(format!("{target}: "), value);
            }
            Ok((_, BoundEdit::Inactive)) => {
                let target = self.aux_turn_target_label(&turn);
                self.show_toast(format!("{target} not active"));
            }
            Err(error) => {
                self.show_toast(error.clone());
                return Err(error);
            }
        }
        Ok(())
    }

    /// Turns a bound key one detent like an Aux turn: its label and what the turn did.
    pub(super) fn turn_bound_key(
        &mut self,
        key: &str,
        label: &str,
        delta: i8,
        coarse: bool,
    ) -> Result<(String, BoundEdit), String> {
        if let Some(value) = self.turn_generated_behavior_target(key, delta, coarse)? {
            let shown = format_display_value(Some(key), value);
            return Ok((label.into(), BoundEdit::Shown(shown)));
        }
        let before = self.menu_row_value(key);
        if self.menu.turn_key_with_precision(key, delta, coarse) {
            return Ok((label.into(), self.apply_bound_menu_edit(key, before)?));
        }
        if let Some(value) = self.turn_hidden_sample_slot(key, delta, coarse) {
            let shown = format_display_value(Some(key), value);
            return Ok((label.into(), BoundEdit::Shown(shown)));
        }
        Ok(match self.hidden_timing_item(key) {
            Some(hidden) => (
                hidden.label.clone(),
                BoundEdit::Shown(row_value_text(&hidden)),
            ),
            None => (label.into(), BoundEdit::Inactive),
        })
    }

    /// Applies a bound control's edit to a menu row whose value was `before`, and reports the
    /// row as it is afterwards. An edit that leaves the row as it was (a turn held at an end, a
    /// bool already set its way) applies nothing. One the apply undoes while toasting why is
    /// refused, so that toast stands; one it quietly clamps back shows the value that stayed.
    pub(super) fn apply_bound_menu_edit(
        &mut self,
        key: &str,
        before: Option<String>,
    ) -> Result<BoundEdit, String> {
        let edited = self.menu_row_value(key);
        if edited != before {
            let toast_before = self.toast_mark();
            self.apply_or_schedule_menu_key(key)?;
            if self.menu_row_value(key) == before && self.toast_mark() != toast_before {
                return Ok(BoundEdit::Refused);
            }
        }
        let shown = self
            .menu_row_value(key)
            .map(|value| format_display_value(Some(key), value))
            .unwrap_or_else(|| "changed".into());
        Ok(BoundEdit::Shown(shown))
    }

    /// Which toast is up: every `show_toast` sets a fresh expiry.
    pub(super) fn toast_mark(&self) -> (Option<std::time::Instant>, Option<String>) {
        let message = self
            .display
            .toast
            .as_ref()
            .map(|toast| toast.message.clone());
        (self.display.toast_expires_at, message)
    }

    /// The raw value of a menu row, `None` when the menu does not show it.
    pub(super) fn menu_row_value(&self, key: &str) -> Option<String> {
        self.menu
            .value_for_key(key)
            .or_else(|| self.menu.number_for_key(key).map(|value| value.to_string()))
    }
}

/// What a bound control's edit did: the value its row shows now, `Refused` when the edit was
/// undone and its refusal toast stands, or `Inactive` when nothing offers the key.
pub(super) enum BoundEdit {
    Shown(String),
    Refused,
    Inactive,
}

/// The value a row shows, as a bound control reports it. A turn on a hidden delay time row
/// reports its stored value this way: in note mode Time follows the note, so there is nothing
/// for the turn to change.
pub(super) fn row_value_text(item: &NativeMenuItem) -> String {
    let value = match &item.value {
        NativeMenuValue::Number { value, .. } => value.to_string(),
        NativeMenuValue::Enum { options, selected } => {
            options.get(*selected).cloned().unwrap_or_default()
        }
        _ => return String::new(),
    };
    format_display_value(item.key.as_deref(), value)
}
