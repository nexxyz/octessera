//! The fuzz's menu edits, made as the encoder does: focused, in editing, applied at once, and
//! checked against what the row shows afterwards.

use super::super::*;

/// Picks option `choice` (wrapped) of the menu row `key` and applies it as a menu edit does. A
/// fixed setup's row must be there, so a renamed key cannot turn its phase into a no-op.
pub(super) fn menu_pick(runner: &mut NativeRunner, key: &str, choice: u64) {
    let picked = menu_choose(runner, key, |options| choice as usize % options.len());
    let picked = picked.unwrap_or_else(|| panic!("no menu row {key}"));
    assert_shows(runner, key, &picked);
}

/// Picks option `choice` (wrapped) of the menu row `key` if it is shown, as a random change may
/// find it hidden.
pub(super) fn pick_if_shown(runner: &mut NativeRunner, key: &str, choice: u64) {
    menu_choose(runner, key, |options| choice as usize % options.len());
}

/// Points `layer`'s On, Hold and Off rows and its Live Inst at option `choice` of the Inst rows,
/// so the layer plays one slot on both avenues.
pub(super) fn place_layer(runner: &mut NativeRunner, layer: usize, choice: u64) {
    for row in ["activate", "stable", "deactivate"] {
        menu_pick(
            runner,
            &format!("layers.{layer}.link.mapping.{row}.slot"),
            choice,
        );
    }
    menu_pick(runner, &format!("layers.{layer}.link.liveInst"), choice);
}

/// Picks the option `value` of the menu row `key`, which a fixed setup's row must offer.
pub(super) fn menu_pick_value(runner: &mut NativeRunner, key: &str, value: &str) {
    assert!(
        pick_value_if_shown(runner, key, value),
        "no menu row {key} offering {value}"
    );
    assert_shows(runner, key, value);
}

/// Picks the option `value` of the menu row `key`, if the row is shown and offers it; returns
/// whether it did.
pub(super) fn pick_value_if_shown(runner: &mut NativeRunner, key: &str, value: &str) -> bool {
    menu_choose(runner, key, |options| {
        options
            .iter()
            .position(|option| option == value)
            .unwrap_or(usize::MAX)
    })
    .is_some()
}

/// Picks an option of the enum row `key`; returns the option, if the row was there to pick from.
fn menu_choose(
    runner: &mut NativeRunner,
    key: &str,
    pick: impl FnOnce(&[String]) -> usize,
) -> Option<String> {
    runner.rebuild_menu();
    let Some(crate::native_menu::NativeMenuItem {
        value: crate::native_menu::NativeMenuValue::Enum { options, .. },
        ..
    }) = runner.menu.item_for_key(key)
    else {
        return None;
    };
    let option = options.get(pick(&options)).cloned()?;
    edit(runner, key, |menu| {
        menu.set_enum_value_for_key(key, &option)
    })
    .then_some(option)
}

/// Sets the number row `key`, which a fixed setup's row must be, to `value` within its range.
pub(super) fn menu_number(runner: &mut NativeRunner, key: &str, value: i32) {
    assert!(number_if_shown(runner, key, value), "no menu row {key}");
    assert_shows(runner, key, &value.to_string());
}

/// What the menu row `key` shows, if it is shown: the option of an enum row, the value of a
/// number row, `true` or `false` for an on/off row.
pub(super) fn menu_shown(runner: &mut NativeRunner, key: &str) -> Option<String> {
    use crate::native_menu::NativeMenuValue;
    runner.rebuild_menu();
    let item = runner.menu.item_for_key(key)?;
    match item.value {
        NativeMenuValue::Enum { options, selected } => options.get(selected).cloned(),
        NativeMenuValue::Number { value, .. } => Some(value.to_string()),
        NativeMenuValue::Bool { value } => Some(value.to_string()),
        _ => None,
    }
}

/// The menu row `key` shows `expected` once its edit applied: the option of an enum row, the
/// value of a number row, so a silent clamp or a row of another kind fails.
fn assert_shows(runner: &mut NativeRunner, key: &str, expected: &str) {
    let shown = menu_shown(runner, key);
    assert_eq!(shown.as_deref(), Some(expected), "menu row {key}");
}

/// Turns the on/off row `key`, which a fixed setup's row must be, on or off as a menu edit does;
/// returns whether it changed.
pub(super) fn menu_bool(runner: &mut NativeRunner, key: &str, on: bool) -> bool {
    use crate::native_menu::NativeMenuValue;
    runner.rebuild_menu();
    let changed = runner.menu.set_bool_value_for_key(key, on);
    if changed {
        runner.apply_or_schedule_menu_key(key).unwrap();
    }
    runner.rebuild_menu();
    let shown = runner.menu.item_for_key(key).map(|item| item.value);
    assert!(
        matches!(shown, Some(NativeMenuValue::Bool { value }) if value == on),
        "menu row {key} shows {shown:?}, not {on}"
    );
    changed
}

/// Sets the number row `key` if it is shown; returns whether it was.
pub(super) fn number_if_shown(runner: &mut NativeRunner, key: &str, value: i32) -> bool {
    runner.rebuild_menu();
    edit(runner, key, |menu| {
        menu.set_number_value_for_key(key, value)
    })
}

/// Edits the menu row `key` as the encoder does: focused and in editing while it applies.
/// Returns whether the row was there to focus.
fn edit(
    runner: &mut NativeRunner,
    key: &str,
    set: impl FnOnce(&mut NativeMenuModel) -> bool,
) -> bool {
    if !runner.menu.focus_item_key(key) {
        return false;
    }
    runner.menu.state.editing = true;
    if set(&mut runner.menu) {
        runner.apply_or_schedule_menu_key(key).unwrap();
        assert!(runner.pending.pending_menu_apply.is_none(), "{key} waits");
    }
    runner.menu.state.editing = false;
    true
}
