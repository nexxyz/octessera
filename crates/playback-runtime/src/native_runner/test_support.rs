use super::{NativeOledMode, NativeRunner, Value};
use crate::protocol::RunnerMessage;
use std::time::{Duration, Instant};

impl NativeRunner {
    pub fn test_config_payload(&self) -> Value {
        self.config_payload()
    }

    /// Turns menu row `key` by `delta` as an edit does.
    pub fn test_turn_menu_key(&mut self, key: &str, delta: i8) {
        assert!(self.menu.focus_item_key(key), "{key}");
        self.menu.turn_key(key, delta);
        self.apply_or_schedule_menu_key(key).unwrap();
    }

    pub fn test_menu_build_count(&self) -> usize {
        self.menu.rebuild_count
    }

    pub fn test_set_midi_enabled(&mut self, enabled: bool) {
        self.catch_up_menu();
        self.menu.set_bool_value_for_key("midiEnabled", enabled);
        self.apply_or_schedule_menu_key("midiEnabled")
            .expect("midiEnabled menu edit");
        assert_eq!(
            self.midi.enabled, enabled,
            "midiEnabled menu row is missing"
        );
    }

    #[cfg(test)]
    pub fn test_bump_audio_config_revision(&mut self) {
        self.audio_revisions.revision = self.audio_revisions.revision.saturating_add(1);
    }

    pub fn test_device_config_payload(payload: Value) -> Result<Value, String> {
        super::device_config_payload_from_payload(payload)
    }

    pub fn test_confirmation_is_open(&self) -> bool {
        self.display.confirm_dialog.is_some()
    }

    pub fn test_focus_menu_item(&mut self, key: &str) -> Result<String, String> {
        let label = self
            .menu
            .item_for_key(key)
            .map(|item| item.label)
            .ok_or_else(|| format!("native menu item key not found: {key}"))?;
        if !self.menu.focus_item_key(key) {
            return Err(format!("native menu item key could not be focused: {key}"));
        }
        Ok(label)
    }

    pub fn test_current_menu_label(&self) -> Option<String> {
        self.menu.current_label().map(str::to_owned)
    }

    pub fn test_current_menu_path(&self) -> String {
        self.menu.current_focus_path()
    }

    pub fn test_menu_cursor(&self) -> usize {
        self.menu.state.cursor
    }

    /// Puts the autosave's real-time deadline out of reach, so a slow test meets none.
    pub fn test_hold_autosave(&mut self) {
        let due = Instant::now() + Duration::from_secs(3600);
        self.pending.pending_autosave_payload_due_at = Some(due);
    }

    pub fn test_set_display_time(&mut self, now: Instant) {
        self.display.transients.set_test_now(now);
    }

    pub fn test_advance_display_time(&mut self, elapsed: Duration) {
        let now = self.display.transients.now() + elapsed;
        self.display.transients.set_test_now(now);
    }

    /// Taps the Tempo page's Tap tile again, `gap` after the last tap.
    pub fn test_tap_tempo_after(&mut self, gap: Duration) -> Result<Vec<RunnerMessage>, String> {
        let last = self.play_live.tempo_taps.last().ok_or("no tap yet")?;
        self.handle_play_tempo_press_at(0, 7, *last + gap);
        self.messages_with_snapshot()
    }

    pub fn test_set_oled_off(&mut self) {
        self.display.oled_mode = NativeOledMode::Off;
        self.display.oled_splash_text.clear();
        self.display.oled_splash_until = None;
    }

    pub fn test_fail_next_snapshot(&self) {
        self.test_snapshot_failure.set(true);
    }

    pub fn test_menu_sibling_labels(&self) -> Vec<String> {
        self.menu
            .current_siblings()
            .iter()
            .map(|item| item.label.clone())
            .collect()
    }

    /// The plain root menu shows: no page, edit or performance view.
    pub fn test_menu_at_root(&self) -> bool {
        self.menu.state.stack.is_empty()
            && !self.menu.state.editing
            && !self.shows_performance_view()
    }

    pub fn test_menu_value(&self, key: &str) -> Option<String> {
        self.menu.value_for_key(key)
    }

    pub fn test_menu_number(&self, key: &str) -> Option<i32> {
        self.menu.number_for_key(key)
    }

    pub fn test_active_play_mode(&self) -> &str {
        self.active_play_mode.wire_name()
    }

    pub fn test_transport_pulse(&self) -> u64 {
        self.transport.current_ppqn_pulse
    }

    pub fn test_display_title(&self) -> String {
        self.snapshot()
            .ok()
            .and_then(|snapshot| snapshot["display"]["title"].as_str().map(str::to_owned))
            .unwrap_or_default()
    }

    /// The line the display's selection bar is on.
    pub fn test_selected_display_line(&self) -> Option<String> {
        let snapshot = self.snapshot().ok()?;
        let row = usize::try_from(snapshot["selectedRow"].as_u64()?).ok()?;
        snapshot["display"]["lines"][row]
            .as_str()
            .map(str::to_owned)
    }

    pub fn test_display_lines(&self) -> Vec<String> {
        self.snapshot()
            .ok()
            .and_then(|snapshot| {
                snapshot["display"]["lines"].as_array().map(|lines| {
                    lines
                        .iter()
                        .filter_map(|line| line.as_str().map(str::to_owned))
                        .collect()
                })
            })
            .unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use crate::{NativeRunner, NativeRunnerConfig};

    #[test]
    fn focuses_update_item_by_stable_key() {
        let mut runner = NativeRunner::new(NativeRunnerConfig {
            jack_audio_required: true,
            ..NativeRunnerConfig::default()
        })
        .unwrap();

        assert_eq!(
            runner.test_focus_menu_item("system.updateApply").unwrap(),
            "Apply"
        );
        assert_eq!(runner.menu.current_key(), Some("system.updateApply"));
    }
}
