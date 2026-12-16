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
            Ok(Some(_)) if self.shows_aux_view() => self.mark_aux_view_turn(index, shifted),
            Ok(Some((_, value))) => {
                let target = self.aux_turn_target_label(&turn);
                self.show_or_queue_aux_turn_toast(format!("{target}: "), value);
            }
            Ok(None) => {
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

    /// Turns a bound key one detent like an Aux turn: its label and new value, `None` when no
    /// row turns it.
    pub(super) fn turn_bound_key(
        &mut self,
        key: &str,
        label: &str,
        delta: i8,
        coarse: bool,
    ) -> Result<Option<(String, String)>, String> {
        if let Some(value) = self.turn_generated_behavior_target(key, delta, coarse)? {
            return Ok(Some((label.into(), format_display_value(Some(key), value))));
        }
        let row_value = |runner: &Self| {
            runner.menu.value_for_key(key).or_else(|| {
                runner
                    .menu
                    .number_for_key(key)
                    .map(|value| value.to_string())
            })
        };
        let before = row_value(self);
        if self.menu.turn_key_with_precision(key, delta, coarse) {
            let after = row_value(self);
            // A turn held at an end, or a bool already set its way, edits nothing.
            if after != before {
                self.apply_or_schedule_menu_key(key)?;
            }
            let value = after
                .map(|value| format_display_value(Some(key), value))
                .unwrap_or_else(|| "changed".into());
            return Ok(Some((label.into(), value)));
        }
        if let Some(value) = self.turn_hidden_sample_slot(key, delta, coarse) {
            return Ok(Some((label.into(), format_display_value(Some(key), value))));
        }
        Ok(self
            .hidden_delay_time_item(key)
            .map(|hidden| (hidden.label.clone(), row_value_text(&hidden))))
    }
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
        NativeMenuValue::Bool { value } => if *value { "on" } else { "off" }.into(),
        _ => return String::new(),
    };
    format_display_value(item.key.as_deref(), value)
}
