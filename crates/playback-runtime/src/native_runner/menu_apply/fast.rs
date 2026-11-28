use std::time::{Duration, Instant};

use super::super::NativeRunner;
pub(super) use super::fast_structural::structural_draft_key;

impl NativeRunner {
    pub(in crate::native_runner) fn apply_or_schedule_menu_key(
        &mut self,
        key: &str,
    ) -> Result<(), String> {
        let started = menu_key_profile_enabled().then(Instant::now);
        let result = self.apply_or_schedule_menu_key_inner(key);
        if let Some(started) = started {
            log_menu_key_duration("apply", key, started.elapsed());
        }
        result
    }

    fn apply_or_schedule_menu_key_inner(&mut self, key: &str) -> Result<(), String> {
        if self.apply_menu_key_fast(key) {
            self.clear_link_arp_state_for_menu_key(key);
            return Ok(());
        }
        if self.apply_binding_range_key_fast(key) {
            self.clear_link_arp_state_for_menu_key(key);
            return Ok(());
        }
        if structural_draft_key(key) {
            let result = self.commit_structural_draft_key(key);
            if result.is_ok() {
                self.clear_link_arp_state_for_menu_key(key);
            }
            return result;
        }
        if self.should_defer_menu_key(key) {
            self.schedule_deferred_menu_apply(key);
            return Ok(());
        }
        Err(format!(
            "unhandled menu edit key `{key}`; add an explicit keyed apply handler"
        ))
    }

    fn should_defer_menu_key(&self, key: &str) -> bool {
        key == "playMode"
            || key == "play.fx.type"
            || key == "system.draftName"
            || key.starts_with("layers.") && key.ends_with(".name")
            || key.starts_with("instruments.") && key.ends_with(".name")
            || key.starts_with("mixer.buses.") && key.ends_with(".name")
            || structural_draft_key(key)
    }

    pub(in crate::native_runner) fn apply_menu_key_fast(&mut self, key: &str) -> bool {
        if key == "play.fx.type" {
            return self.fast_play_fx_type_key(key);
        }
        if key == "play.fx.target" || key.starts_with("play.fx.params.") {
            return self.fast_play_fx_value_key(key);
        }
        if let Some(applied) = self.apply_runtime_menu_key_fast(key) {
            return applied;
        }
        if let Some(applied) = self.apply_auto_name_menu_key_fast(key) {
            return applied;
        }
        if let Some(applied) = self.apply_fx_menu_key_fast(key) {
            return applied;
        }
        if let Some(applied) = self.apply_random_menu_key_fast(key) {
            return applied;
        }
        if let Some(applied) = self.apply_layer_menu_key_fast(key) {
            return applied;
        }
        if let Some(applied) = self.apply_behavior_config_menu_key_fast(key) {
            return applied;
        }
        if let Some(applied) = self.apply_link_menu_key_fast(key) {
            return applied;
        }
        if let Some(applied) = self.apply_midi_cc_menu_key_fast(key) {
            return applied;
        }
        if let Some(applied) = self.apply_faders_menu_key_fast(key) {
            return applied;
        }
        if let Some(applied) = self.apply_fader_tile_menu_key_fast(key) {
            return applied;
        }
        self.apply_instrument_menu_key_fast(key).unwrap_or(false)
    }

    pub(in crate::native_runner) fn show_instrument_identity_rows(&mut self, index: usize) {
        let config = self.menu_config();
        self.menu.show_instrument_identity(&config, index);
    }

    pub(in crate::native_runner) fn show_instruments_rows(&mut self, slots: &[usize]) {
        if slots.is_empty() {
            return;
        }
        let config = self.menu_config();
        for slot in slots {
            self.menu.show_instrument_rows(&config, *slot);
        }
    }

    pub(in crate::native_runner) fn show_instrument_rows_around_key(
        &mut self,
        index: usize,
        key: &str,
    ) {
        self.menu.show_instrument_rows(&self.menu_config(), index);
        self.menu.keep_focus_on_key(key);
    }

    /// Drops the Arp runs of the layer an edit belongs to, except for a Live Inst edit, which
    /// leaves the layer's events and their runs alone.
    fn clear_link_arp_state_for_menu_key(&mut self, key: &str) {
        if key.ends_with(".link.liveInst") {
            return;
        }
        if key == "algorithmStep" || key == "behaviorId" {
            self.clear_link_arp_state_for_layer(self.active_layer_index);
            return;
        }
        let Some(rest) = key.strip_prefix("layers.") else {
            return;
        };
        let Some((index, _)) = rest.split_once('.') else {
            return;
        };
        if let Ok(index) = index.parse::<usize>() {
            self.clear_link_arp_state_for_layer(index);
        }
    }
}

fn menu_key_profile_enabled() -> bool {
    std::env::var("OCTESSERA_PI_UI_PROFILE")
        .map(|value| {
            matches!(
                value.trim().to_ascii_lowercase().as_str(),
                "1" | "true" | "profile" | "ui" | "yes" | "on"
            )
        })
        .unwrap_or(false)
}

fn log_menu_key_duration(stage: &str, key: &str, duration: Duration) {
    if duration >= Duration::from_millis(5) {
        eprintln!(
            "menu-key-profile stage={stage} key={key} duration_us={}",
            duration.as_micros()
        );
    }
}

pub(in crate::native_runner) fn value_changed<T: PartialEq>(target: &mut T, value: T) -> bool {
    if *target == value {
        false
    } else {
        *target = value;
        true
    }
}
