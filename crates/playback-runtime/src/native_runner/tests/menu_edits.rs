//! Menu edits in tests: a row turned or applied as a turn of it does, with its world checked.

use super::*;

impl NativeRunner {
    /// Applies the selected row as a turn of it does: while it is edited. Without that a behavior
    /// setting compares with its own turned row and changes nothing, so its world is checked.
    pub(in crate::native_runner) fn apply_current_menu_edit(&mut self) -> Result<(), String> {
        let key = self
            .menu
            .current_key()
            .map(str::to_string)
            .ok_or("no menu row is selected")?;
        let editing = std::mem::replace(&mut self.menu.state.editing, true);
        let applied = self.apply_or_schedule_menu_key(&key);
        self.menu.state.editing = editing;
        applied?;
        if let Some((layer, field)) = self.active_behavior_setting(&key) {
            let state = self.serialized_state_for_layer(layer)?;
            let world = platform_core::world_setting(&state, field).map(|value| {
                let text = value.as_str().map(str::to_string);
                text.unwrap_or_else(|| value.to_string())
            });
            let number = self
                .menu
                .number_for_key(&key)
                .map(|value| value.to_string());
            let shown = number.or_else(|| self.menu.value_for_key(&key));
            assert_eq!(world, shown, "{key} did not apply");
        }
        Ok(())
    }

    pub(in crate::native_runner) fn edit_menu_key(
        &mut self,
        key: &str,
        delta: i8,
    ) -> Result<(), String> {
        assert!(self.menu.focus_item_key(key), "{key} is not in the menu");
        self.menu.turn_key(key, delta);
        self.apply_current_menu_edit()
    }

    pub(in crate::native_runner) fn apply_menu_key_edit(
        &mut self,
        key: &str,
    ) -> Result<(), String> {
        assert!(self.menu.focus_item_key(key), "{key} is not in the menu");
        self.apply_current_menu_edit()
    }
}
