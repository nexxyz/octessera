//! Grid presses and releases outside the modals: assign modes, Play pages, layer and page
//! selection, and the active layer's engine. Each press the grid takes is remembered until its
//! release, so the release reaches the grid even when a modal opened in between.

use super::super::grid_assign::GridAssign;
use super::super::play_pages::{ActivePlayMode, PlayBank, PlayMode};
use super::super::{
    display_layer_index_from_y, DeviceInput, NativeRunner, RuntimeTransportState, GRID_HEIGHT,
    GRID_WIDTH, LAYER_COUNT,
};
use crate::protocol::RunnerMessage;

/// The bit of tile `x`, `y` in a 64-tile mask; none off the grid.
pub(super) fn grid_bit(x: usize, y: usize) -> u64 {
    if x < GRID_WIDTH && y < GRID_HEIGHT {
        1 << (y * GRID_WIDTH + x)
    } else {
        0
    }
}

impl NativeRunner {
    pub(super) fn handle_grid_press_input(
        &mut self,
        x: usize,
        y: usize,
    ) -> Result<Vec<RunnerMessage>, String> {
        self.display.ui.grid_held |= grid_bit(x, y);
        if self.handle_grid_assign_press(x, y) {
            return self.messages_with_snapshot();
        }
        if self.active_play_mode == ActivePlayMode::Page(PlayMode::Transpose)
            && x == 0
            && self.display.ui.shift_held
        {
            self.toggle_all_play_transpose_layers();
        } else if self.display.ui.combined_modifier_held && x == 0 {
            self.toggle_layer_trigger_gate(display_layer_index_from_y(y));
        } else if self.display.ui.combined_modifier_held && x == GRID_WIDTH - 1 {
            self.select_play_page_from_fn_grid(PlayBank::Musical, y);
        } else if self.display.ui.fn_held && x == 0 && !self.display.ui.shift_held {
            self.select_active_layer(display_layer_index_from_y(y))?;
            self.active_play_mode = ActivePlayMode::None;
            self.display.ui.layer_select_tile = Some((x, y));
        } else if self.display.ui.fn_held && x == GRID_WIDTH - 1 && !self.display.ui.shift_held {
            self.select_play_page_from_fn_grid(PlayBank::Technical, y);
        } else if self.display.ui.shift_held
            && !self.display.ui.fn_held
            && self.active_play_mode == ActivePlayMode::None
        {
            if !self.handle_param_mod_grid_press(x, y) {
                self.mark_grid_input_dirty(self.active_layer_index);
                self.display.ui.grid_taken[self.active_layer_index] |= grid_bit(x, y);
                let result = self.active_engine_input_result(DeviceInput::GridPress { x, y })?;
                return self.messages_with_input_result(result);
            }
        } else if self.active_play_mode != ActivePlayMode::None
            && (self.display.ui.fn_held || self.display.ui.combined_modifier_held)
        {
            // The navigation overlay hides the page, so a stray tile must not edit it.
        } else if self.fader_action_tile(x) {
            return self.handle_fader_tile_press(x, y);
        } else if let ActivePlayMode::Page(mode) = self.active_play_mode {
            let effects = self.handle_play_grid_press(mode, x, y);
            if !effects.is_empty() {
                return self.messages_with_effects(effects);
            }
        } else {
            self.mark_grid_input_dirty(self.active_layer_index);
            self.display.ui.grid_taken[self.active_layer_index] |= grid_bit(x, y);
            let result = self.active_engine_input_result(DeviceInput::GridPress { x, y })?;
            return self.messages_with_input_result(result);
        }
        self.messages_with_snapshot()
    }

    pub(super) fn handle_grid_release_input(
        &mut self,
        x: usize,
        y: usize,
    ) -> Result<Vec<RunnerMessage>, String> {
        self.display.ui.grid_held &= !grid_bit(x, y);
        let layer_select = self.display.ui.layer_select_tile == Some((x, y));
        let assigning = matches!(
            self.grid_assign,
            Some(GridAssign::Drum { .. } | GridAssign::MidiDrum { .. })
        );
        let (fx_effects, xy_held) = if layer_select || assigning {
            (None, false)
        } else {
            (
                self.play_fx_release_effects(x, y),
                self.xy.touch.active && self.play_live.xy_held_tile == Some((x, y)),
            )
        };
        let on_play_page = !(layer_select || assigning)
            && (self.active_play_mode != ActivePlayMode::None || fx_effects.is_some() || xy_held);
        if layer_select {
            self.display.ui.layer_select_tile = None;
        } else if on_play_page {
            self.release_fader_tile(x, y);
            if xy_held {
                self.handle_play_xy_release();
            }
        }
        // The release's own bookkeeping is done, so the tile's live keys end last.
        self.let_up_live_tile(x, y);
        let reaches_engine = !(layer_select || assigning || on_play_page);
        // A layer that took the press gets the finger-up even when another layer or a page takes
        // it now, so its behavior lets the tile up too.
        let mut messages = Vec::new();
        for layer in 0..LAYER_COUNT {
            let taken = &mut self.display.ui.grid_taken[layer];
            let took = *taken & grid_bit(x, y) != 0;
            *taken &= !grid_bit(x, y);
            if !took || (reaches_engine && layer == self.active_layer_index) {
                continue;
            }
            self.mark_grid_input_dirty(layer);
            let result =
                self.layer_engine_input_result(layer, DeviceInput::GridRelease { x, y })?;
            messages.extend(self.layer_input_result_messages(layer, result)?);
        }
        messages.extend(if layer_select {
            if self.pending.presentation_deferred
                && self.transport.transport == RuntimeTransportState::Playing
            {
                self.messages_without_presentation()?
            } else {
                self.messages_with_snapshot()?
            }
        } else if assigning {
            self.messages_with_snapshot()?
        } else if on_play_page {
            match fx_effects.filter(|effects| !effects.is_empty()) {
                Some(effects) => self.messages_with_effects(effects)?,
                None => self.messages_with_snapshot()?,
            }
        } else {
            self.mark_grid_input_dirty(self.active_layer_index);
            let result = self.active_engine_input_result(DeviceInput::GridRelease { x, y })?;
            self.messages_with_input_result(result)?
        });
        Ok(messages)
    }

    fn mark_grid_input_dirty(&mut self, layer: usize) {
        if self.layers[layer].engine.behavior() == platform_core::NativeBehavior::Looper {
            self.mark_fast_autosave_dirty();
        } else {
            self.mark_config_dirty();
        }
    }
}
