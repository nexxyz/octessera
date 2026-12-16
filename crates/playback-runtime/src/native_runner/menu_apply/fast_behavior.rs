use super::super::NativeRunner;

impl NativeRunner {
    pub(super) fn apply_behavior_config_menu_key_fast(&mut self, key: &str) -> Option<bool> {
        super::super::parse_behavior_setting_key(key)?;
        if let Err(error) = self.apply_behavior_config_menu_key(key) {
            self.show_toast(error);
            self.restore_behavior_config_menu_value(key);
        }
        Some(true)
    }
}
