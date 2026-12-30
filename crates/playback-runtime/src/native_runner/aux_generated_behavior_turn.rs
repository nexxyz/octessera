use crate::native_menu::{curved_edit_value, NativeMenuValue};

use super::{NativeRunner, Value};

impl NativeRunner {
    pub(super) fn turn_generated_behavior_target(
        &mut self,
        key: &str,
        delta: i8,
        coarse: bool,
    ) -> Result<Option<String>, String> {
        let Some((value, changed)) = self
            .generated_behavior_target_item(key)
            .and_then(|item| turned_value(item.value, delta, coarse))
        else {
            return Ok(None);
        };
        if changed {
            self.apply_generated_behavior_target_value(key, &value)?;
        }
        Ok(Some(value))
    }

    pub(super) fn apply_generated_behavior_target_value(
        &mut self,
        key: &str,
        value: &str,
    ) -> Result<(), String> {
        if let Some(index) = super::modulation::parse_layer_algorithm_step_binding_key(key) {
            let pulses = super::note_unit_to_pulses(value);
            if index >= self.layers.len() {
                return Err(format!(
                    "algorithm step layer is outside the supported range: {index}"
                ));
            }
            self.set_layer_step_rate_pulses(index, pulses);
            self.menu.set_enum_value_for_key(key, value);
            if index == self.active_layer_index {
                self.menu.set_enum_value_for_key("algorithmStep", value);
            }
            self.rebase_and_recompose_modulation_key(key);
            self.mark_fast_autosave_dirty();
            return Ok(());
        }
        if let Some(index) = super::sound_listening::parse_listen_to_key(key) {
            self.set_listen_to(index, value);
            self.menu.set_enum_value_for_key(key, value);
            self.rebase_and_recompose_modulation_key(key);
            self.mark_fast_autosave_dirty();
            return Ok(());
        }
        let (index, field) = self
            .active_behavior_setting(key)
            .ok_or_else(|| format!("behavior config key is not active: `{key}`"))?;
        self.apply_layer_behavior_config_deltas(
            index,
            &[(field.into(), parse_generated_value(value))],
        )?;
        Ok(())
    }
}

pub(super) fn parse_generated_value(value: &str) -> Value {
    value
        .parse::<i64>()
        .map(Value::from)
        .unwrap_or_else(|_| match value {
            "true" => Value::Bool(true),
            "false" => Value::Bool(false),
            _ => Value::String(value.into()),
        })
}

/// An off-menu row's value one detent on, as its row would turn, and whether that changed it.
pub(super) fn turned_value(
    value: NativeMenuValue,
    delta: i8,
    coarse: bool,
) -> Option<(String, bool)> {
    match value {
        NativeMenuValue::Enum { options, selected } => {
            let next = turn_index(selected, options.len(), delta)?;
            Some((options.get(next)?.clone(), next != selected))
        }
        NativeMenuValue::Number {
            value,
            min,
            max,
            step,
            curve,
        } => {
            let next = curved_edit_value(value, (min, max, step), curve, delta, coarse);
            Some((next.to_string(), next != value))
        }
        NativeMenuValue::Bool { value } => Some(((delta > 0).to_string(), (delta > 0) != value)),
        _ => None,
    }
}

fn turn_index(selected: usize, len: usize, delta: i8) -> Option<usize> {
    (len > 0).then(|| (selected as i32 + i32::from(delta)).clamp(0, len as i32 - 1) as usize)
}
