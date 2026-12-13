use crate::protocol::RuntimePlatformEffect;

use super::grid_assign::GridAssign;
use super::pan_mapping::touch_pan_pos_from_grid_x;
use super::play_fx::config::PlayFxConfig;
use super::play_pages::PlayMode;
use super::{
    NativePlayFxAssignment, NativeRunner, TriggerProbabilityMode, GRID_HEIGHT, GRID_WIDTH,
};

pub(super) const MIX_MASTER_COLUMN: usize = 5;

impl NativeRunner {
    pub(super) fn handle_play_fx_assignment_grid_press(&mut self, x: usize, y: usize) {
        let Some(GridAssign::PlayFx(config)) = self.grid_assign.take() else {
            return;
        };
        let same_existing = self.play_fx_assignments.iter().any(|assignment| {
            assignment.x == x && assignment.y == y && assignment.config == config
        });
        self.play_fx_assignments.retain(|assignment| {
            assignment.x != x || assignment.y != y || assignment.config != config
        });
        if same_existing {
            self.mark_config_dirty();
            self.show_toast("Cleared");
            return;
        }
        self.play_fx_assignments
            .retain(|assignment| assignment.x != x || assignment.y != y);
        let toast = format!("FX {}", play_fx_type_label(&config));
        if config.fx_type != "none" {
            self.play_fx_assignments
                .push(NativePlayFxAssignment { x, y, config });
        }
        self.mark_config_dirty();
        self.show_toast(toast);
    }

    pub(super) fn handle_play_grid_press(
        &mut self,
        mode: PlayMode,
        x: usize,
        y: usize,
    ) -> Vec<RuntimePlatformEffect> {
        match mode {
            PlayMode::Mix if self.display.ui.shift_held => self.handle_play_mix_bus_press(x, y),
            PlayMode::Mix if y == 0 => self.toggle_instrument_mute(x),
            PlayMode::Mix => {
                if self.instrument_has_audio(x) {
                    let volume = ((y as f32 / (GRID_HEIGHT - 1) as f32) * 100.0).round() as i32;
                    let key = format!("instruments.{x}.mixer.volume");
                    self.set_play_menu_number_toasting(&key, volume, &format!("I{} vol", x + 1));
                }
            }
            PlayMode::Pan => self.handle_play_pan_press(x, y),
            PlayMode::Route => self.handle_play_route_press(x, y),
            PlayMode::Tempo => self.handle_play_tempo_press(x, y),
            PlayMode::Lfo => self.handle_play_lfo_press(x, y),
            PlayMode::Faders => self.handle_play_faders_press(x, y),
            PlayMode::Rate => self.handle_play_rate_press(x, y),
            PlayMode::Xy => self.handle_play_xy_press(x, y),
            PlayMode::TriggerGate => self.handle_trigger_gate_grid_press(x, y),
            PlayMode::Transpose => self.handle_play_transpose_grid_press(x, y),
            PlayMode::Fx => return self.play_fx_press_effects(x, y),
        }
        Vec::new()
    }

    /// The Mix page's Shift view: buses B1..B4 in columns 0..3, master in column 5.
    fn handle_play_mix_bus_press(&mut self, x: usize, y: usize) {
        let volume = ((y as f32 / (GRID_HEIGHT - 1) as f32) * 100.0).round() as u8;
        match x {
            0..=3 if y == 0 => self.toggle_bus_mute(x),
            0..=3 => self.set_play_menu_number_toasting(
                &format!("mixer.buses.{x}.volume"),
                volume.into(),
                &format!("B{} vol", x + 1),
            ),
            MIX_MASTER_COLUMN if y > 0 => {
                self.set_play_menu_number_toasting("masterVolume", volume.into(), "Master vol");
                self.save_system_change();
            }
            _ => {}
        }
    }

    /// Bus-routed instruments pan their bus; their own pan has no menu row then but is kept.
    fn handle_play_pan_press(&mut self, x: usize, y: usize) {
        let pan_pos = i32::from(touch_pan_pos_from_grid_x(x));
        if !self.instrument_has_audio(y) {
            return;
        }
        let Some(bus_index) = self.instruments[y].route.bus_index() else {
            let key = format!("instruments.{y}.mixer.pan");
            self.set_play_menu_number_toasting(&key, pan_pos, &format!("I{} pan", y + 1));
            return;
        };
        if self.fast_instrument_pan_key(y, Some(pan_pos)) {
            self.mark_fast_autosave_dirty();
        }
        let key = format!("mixer.buses.{bus_index}.pan");
        self.set_play_menu_number_toasting(&key, pan_pos, &format!("B{} pan", bus_index + 1));
    }

    /// Writes and dispatches `key` as a Play page press does, then toasts `head` and the row's
    /// value as the menu shows it.
    fn set_play_menu_number_toasting(&mut self, key: &str, value: i32, head: &str) {
        self.menu.set_number_value_for_key(key, value);
        if !self.dispatch_play_menu_key(key) {
            return;
        }
        let shown = self.menu.number_for_key(key).unwrap_or(value);
        let label = crate::native_menu::format_values::format_display_value(Some(key), shown);
        self.show_toast(format!("{head} {label}"));
    }

    /// A Play page press dispatches the menu row it wrote like a turn would, so the row and
    /// modulation follow; an error shows as a toast. Returns whether the edit applied.
    pub(super) fn dispatch_play_menu_key(&mut self, key: &str) -> bool {
        match self.apply_or_schedule_menu_key(key) {
            Ok(()) => true,
            Err(error) => {
                self.show_toast(error);
                false
            }
        }
    }

    pub(super) fn handle_play_xy_press(&mut self, x: usize, y: usize) {
        self.handle_play_xy_press_at(x, y, std::time::Instant::now());
    }

    pub(super) fn handle_play_xy_press_at(&mut self, x: usize, y: usize, now: std::time::Instant) {
        self.play_live.xy_latched = self.display.ui.shift_held;
        self.play_live.xy_held_tile = Some((x, y));
        let physical_x = x.min(GRID_WIDTH - 1) as f32 / (GRID_WIDTH - 1) as f32;
        let physical_y = y.min(GRID_HEIGHT - 1) as f32 / (GRID_HEIGHT - 1) as f32;
        self.xy.touch.display_x = physical_x;
        self.xy.touch.display_y = physical_y;
        self.xy.touch.active = true;
        if self.retarget_xy_runtime_sources_at(now, false) {
            if let Err(error) = self.process_dirty_modulation_step(true) {
                self.show_modulation_unavailable(&error);
            }
        }
    }

    pub(super) fn handle_play_xy_release(&mut self) {
        self.handle_play_xy_release_at(std::time::Instant::now());
    }

    pub(super) fn handle_play_xy_release_at(&mut self, now: std::time::Instant) {
        self.play_live.xy_held_tile = None;
        if self.xy.release == "reset-center" && !self.play_live.xy_latched {
            self.xy.touch.display_x = 0.5;
            self.xy.touch.display_y = 0.5;
            self.xy.touch.active = false;
            if self.retarget_xy_runtime_sources_at(now, true) {
                if let Err(error) = self.process_dirty_modulation_step(true) {
                    self.show_modulation_unavailable(&error);
                }
            }
        } else {
            self.xy.touch.active = false;
        }
    }

    pub(super) fn handle_trigger_gate_grid_press(&mut self, x: usize, y: usize) {
        match (x, y) {
            (0..=2, _) if !self.layer_is_empty(y) => {
                let mode = TriggerProbabilityMode::ALL[x];
                self.apply_trigger_gate_mode_to_layer(y, mode);
                self.show_trigger_gate_toast(y, mode);
            }
            (5..=7, 0) => {
                let mode = TriggerProbabilityMode::ALL[x - 5];
                self.apply_trigger_gate_mode_to_all_layers(mode);
                self.show_toast(format!("All triggers {}", trigger_gate_label(mode)));
            }
            _ => return,
        }
        self.mark_config_dirty();
    }

    pub(super) fn select_active_layer(&mut self, index: usize) -> Result<(), String> {
        let index = index.min(GRID_HEIGHT.saturating_sub(1));
        if index == self.active_layer_index {
            return Ok(());
        }
        let previous = self.active_layer_index;
        self.switch_active_engine(index)?;
        let previous_items = self.build_menu_items_for_layer(previous);
        let items = self.build_menu_items();
        self.menu
            .show_active_layer_build_items(index, items, Some((previous, previous_items)));
        self.show_toast(self.active_layer_title());
        Ok(())
    }

    pub(super) fn toggle_layer_trigger_gate(&mut self, index: usize) {
        let index = index.min(GRID_HEIGHT.saturating_sub(1));
        if self.layer_is_empty(index) {
            return;
        }
        let Some(layer) = self.layers.get_mut(index) else {
            return;
        };
        let current = layer.link.trigger_probability_mode;
        if current == TriggerProbabilityMode::Zero {
            let restore = layer
                .trigger_gate_restore_mode
                .take()
                .unwrap_or(TriggerProbabilityMode::Full);
            self.apply_trigger_gate_mode_to_layer(index, restore);
            self.show_trigger_gate_toast(index, restore);
        } else {
            self.apply_trigger_gate_mode_to_layer(index, TriggerProbabilityMode::Zero);
            self.layers[index].trigger_gate_restore_mode = Some(current);
            self.show_trigger_gate_toast(index, TriggerProbabilityMode::Zero);
        }
        self.mark_config_dirty();
    }

    /// `L1 triggers 0%`, `custom` or `100%`, as Trigger Prob. Mode shows the mode.
    fn show_trigger_gate_toast(&mut self, index: usize, mode: TriggerProbabilityMode) {
        self.show_toast(format!(
            "L{} triggers {}",
            index + 1,
            trigger_gate_label(mode)
        ));
    }
}

/// A Trigger Prob. Mode as its menu row shows it: `0%`, `custom` or `100%`.
fn trigger_gate_label(mode: TriggerProbabilityMode) -> String {
    crate::native_menu::format_values::format_display_value(
        Some("layers.0.link.triggerProbabilityMode"),
        mode.wire_name(),
    )
}

/// The display name of a Play FX config's type (`filter sweep`, not `filter_sweep`).
pub(super) fn play_fx_type_label(config: &PlayFxConfig) -> String {
    crate::native_menu::format_values::format_display_value(Some("play.fx.type"), &config.fx_type)
}
