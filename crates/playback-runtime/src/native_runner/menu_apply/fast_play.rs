use super::super::launch::LAUNCH_AT_KEY;
use super::super::play_pages::{ActivePlayMode, PlayMode};
use super::super::played_bends::{BEND_GLIDE_KEY, MAX_BEND_GLIDE_MS};
use super::super::{LaunchAt, NativeRunner};
use super::fast::value_changed;

impl NativeRunner {
    pub(super) fn fast_xy_release_menu_key(&mut self) -> bool {
        let Some(value) = self.menu.value_for_key("play.xy.release") else {
            return false;
        };
        if !matches!(value.as_str(), "sample-hold" | "reset-center") {
            return false;
        }
        if value_changed(&mut self.xy.release, value) {
            self.rebase_and_recompose_modulation_key("play.xy.release");
            self.mark_fast_autosave_dirty();
        }
        true
    }

    pub(super) fn fast_xy_smoothing_menu_key(&mut self) -> bool {
        let Some(value) = self.menu.number_for_key("play.xy.smoothingMs") else {
            return false;
        };
        let value = super::super::normalize_xy_smoothing_ms(value.max(0) as u64);
        if value_changed(&mut self.xy.smoothing_ms, value) {
            self.rebase_and_recompose_modulation_key("play.xy.smoothingMs");
            if self.set_xy_smoothing_ms_at(u64::from(value), std::time::Instant::now()) {
                if let Err(error) = self.process_dirty_modulation_step(false) {
                    self.show_modulation_unavailable(&error);
                }
            }
            self.mark_fast_autosave_dirty();
        }
        true
    }

    pub(super) fn fast_bend_glide_menu_key(&mut self) -> bool {
        let Some(value) = self.menu.number_for_key(BEND_GLIDE_KEY) else {
            return false;
        };
        let value = value.clamp(0, MAX_BEND_GLIDE_MS) as u16;
        if value_changed(&mut self.played_bends.glide_ms, value) {
            self.rebase_and_recompose_modulation_key(BEND_GLIDE_KEY);
            self.mark_fast_autosave_dirty();
        }
        true
    }

    pub(super) fn fast_launch_at_menu_key(&mut self) -> bool {
        let value = self.menu.value_for_key(LAUNCH_AT_KEY);
        let Some(value) = value.as_deref().and_then(LaunchAt::from_wire_name) else {
            return false;
        };
        if value_changed(&mut self.launch_at, value) {
            self.rebase_and_recompose_modulation_key(LAUNCH_AT_KEY);
            self.mark_fast_autosave_dirty();
        }
        true
    }

    pub(super) fn fast_xy_invert_menu_key(&mut self, x_axis: bool) -> bool {
        let key = if x_axis {
            "play.xy.invertX"
        } else {
            "play.xy.invertY"
        };
        let Some(value) = self.menu.value_for_key(key).map(|value| value == "true") else {
            return false;
        };
        let changed = if x_axis {
            value_changed(&mut self.xy.invert_x, value)
        } else {
            value_changed(&mut self.xy.invert_y, value)
        };
        if changed {
            self.rebase_and_recompose_modulation_key(key);
            self.resample_xy_runtime_sources();
            if let Err(error) = self.process_dirty_modulation_step(false) {
                self.show_modulation_unavailable(&error);
            }
            self.mark_fast_autosave_dirty();
        }
        true
    }

    pub(super) fn fast_play_mode_menu_key(&mut self) -> bool {
        let Some(play_mode) = self.menu.selected_play_mode() else {
            return false;
        };
        let changed = self.play_mode != play_mode;
        if changed {
            self.play_mode = play_mode;
            if self.menu.is_in_play_root_group() {
                self.active_play_mode = ActivePlayMode::Page(play_mode);
            }
            self.mark_fast_autosave_dirty();
        }
        true
    }

    pub(super) fn fast_play_page_key(&mut self, play_mode: PlayMode) -> bool {
        let changed = self.play_mode != play_mode;
        if changed {
            self.play_mode = play_mode;
            self.mark_fast_autosave_dirty();
        }
        if self.menu.is_in_play_root_group() {
            self.active_play_mode = ActivePlayMode::Page(self.play_mode);
        }
        true
    }
}
