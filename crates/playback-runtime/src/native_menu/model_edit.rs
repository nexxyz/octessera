use super::note_mapping::mark_selected_note_set;
use super::numeric_edit::curved_edit_value;
use super::{NativeMenuModel, NativeMenuValue};

impl NativeMenuModel {
    pub fn turn_with_precision(&mut self, delta: i8, coarse: bool) {
        if self.state.editing {
            turn_value(&mut self.current_item_mut().value, delta, Some(coarse));
        } else {
            self.turn(delta);
        }
    }

    #[cfg(any(test, feature = "test-support"))]
    pub(crate) fn turn_key(&mut self, key: &str, delta: i8) -> bool {
        self.turn_key_value(key, delta, None)
    }

    pub fn turn_key_with_precision(&mut self, key: &str, delta: i8, coarse: bool) -> bool {
        self.turn_key_value(key, delta, Some(coarse))
    }

    fn turn_key_value(&mut self, key: &str, delta: i8, coarse: Option<bool>) -> bool {
        let item = if self.current_key() == Some(key) {
            self.current_item_mut()
        } else if let Some(item) = self.root.find_mut(key) {
            item
        } else {
            return false;
        };
        let turned = turn_value(&mut item.value, delta, coarse);
        mark_selected_note_set(item);
        turned
    }
}

/// Turns a setting's value by `delta` detents, a number along its curve when `coarse` says which
/// steps to take and by its plain step without; `false` for a group or an action.
pub(crate) fn turn_value(value: &mut NativeMenuValue, delta: i8, coarse: Option<bool>) -> bool {
    match value {
        NativeMenuValue::Enum { options, selected } => {
            let max = options.len().saturating_sub(1);
            *selected = selected.saturating_add_signed(isize::from(delta)).min(max);
        }
        NativeMenuValue::Number {
            value,
            min,
            max,
            step,
            curve,
        } => {
            *value = match coarse {
                Some(coarse) => {
                    curved_edit_value(*value, (*min, *max, *step), *curve, delta, coarse)
                }
                None => (*value + i32::from(delta) * *step).clamp(*min, *max),
            };
        }
        NativeMenuValue::Bool { value } => {
            if delta != 0 {
                *value = delta > 0;
            }
        }
        NativeMenuValue::Text {
            value,
            max_len,
            cursor,
        } => turn_text_value(value, *max_len, cursor, delta),
        NativeMenuValue::Group | NativeMenuValue::Action(_) => return false,
    }
    true
}

fn turn_text_value(value: &mut String, max_len: usize, cursor: &mut usize, delta: i8) {
    const CHARSET: &str = " ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789_-";
    if max_len == 0 || delta == 0 {
        return;
    }
    let cursor_pos = (*cursor).min(max_len.saturating_sub(1));
    let mut chars = value.chars().take(max_len).collect::<Vec<_>>();
    if chars.len() <= cursor_pos {
        chars.resize(cursor_pos + 1, ' ');
    }
    let current_index = CHARSET.find(chars[cursor_pos]).unwrap_or(0) as isize;
    let next_index =
        (current_index + isize::from(delta)).rem_euclid(CHARSET.len() as isize) as usize;
    chars[cursor_pos] = CHARSET.as_bytes()[next_index] as char;
    *value = chars.iter().collect();
    *cursor = cursor_pos.min(chars.len());
}
