use std::time::{Duration, Instant};

use super::super::play_fx::config::play_fx_param_key;
use super::super::NativeRunner;
pub(super) use super::fast_structural::structural_draft_key;

impl NativeRunner {
    pub(in crate::native_runner) fn apply_or_schedule_menu_key(
        &mut self,
        key: &str,
    ) -> Result<(), String> {
        let started = menu_key_profile_enabled().then(Instant::now);
        let result = self.apply_or_schedule_menu_key_inner(key);
        if key.ends_with("followTranspose") {
            self.queue_slot_bends();
        }
        if let Some(started) = started {
            log_menu_key_duration("apply", key, started.elapsed());
        }
        result
    }

    fn apply_or_schedule_menu_key_inner(&mut self, key: &str) -> Result<(), String> {
        if self.apply_menu_key_fast(key) {
            return Ok(());
        }
        if self.apply_binding_range_key_fast(key) {
            return Ok(());
        }
        if structural_draft_key(key) {
            return self.commit_structural_draft_key(key);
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
        if key == "play.fx.target" || play_fx_param_key(key).is_some() {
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
        self.with_menu_config(|menu, config| menu.show_instrument_identity(config, index));
    }

    /// Rebuilds the rows of the instruments in `slots`; the cursor stays on its own row and open
    /// groups.
    pub(in crate::native_runner) fn show_instruments_rows(&mut self, slots: &[usize]) {
        if slots.is_empty() {
            return;
        }
        self.with_menu_config(|menu, config| {
            let open_path = menu.open_path_rows();
            for slot in slots {
                menu.show_instrument_rows(config, *slot);
            }
            menu.keep_open_path(&open_path);
        });
    }

    /// Rebuilds instrument `index`'s rows after a change of one of its own rows, from the menu or
    /// from outside it.
    pub(in crate::native_runner) fn show_instrument_rows_keeping_cursor(&mut self, index: usize) {
        self.show_instruments_rows(&[index]);
    }

    /// Rebuilds a Sampler whose Sample Slot changed. A focus on a row of the old slot's Edit
    /// group moves to the same row of the new slot, or to its Loop or Start row when that one
    /// is hidden there.
    pub(in crate::native_runner) fn show_sampler_rows_for_slot(&mut self, index: usize) {
        let slots = format!("instruments.{index}.sample.slots.");
        let slot = self.instruments[index].selected_sample_slot;
        let focus = self.menu.current_key().unwrap_or_default();
        let row = if focus.starts_with(&format!("sample.loaded:{index}:")) {
            let path = self.instruments[index].sample_paths[slot].as_deref();
            format!("sample.loaded:{index}:{slot}:{}", path.unwrap_or("(empty)"))
        } else if focus.starts_with(&format!("sample.choose:{index}:")) {
            format!("sample.choose:{index}:{slot}")
        } else if let Some((_, field)) = focus
            .strip_prefix(&slots)
            .and_then(|rest| rest.split_once('.'))
        {
            format!("{slots}{slot}.{field}")
        } else {
            self.show_instrument_rows_keeping_cursor(index);
            return;
        };
        let mut open_path = self.menu.open_path_rows();
        self.with_menu_config(|menu, config| menu.show_instrument_rows(config, index));
        for row in [
            row,
            format!("{slots}{slot}.loop"),
            format!("{slots}{slot}.startPct"),
        ] {
            if let Some(last) = open_path.rows.last_mut() {
                *last = row;
            }
            if self.menu.keep_open_path(&open_path) {
                return;
            }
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
