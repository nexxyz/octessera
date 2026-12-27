//! Grid presses and releases outside the modals: assign modes, Play pages, layer and page
//! selection, and the active layer's engine. Each press a layer takes is remembered until its
//! release, so the release reaches that layer even when a modal opened in between; a layer
//! switch, a Play page or a grid assignment lets the held presses up at once instead. While a
//! layer whose tiles have levels holds a tile's press, Main turns that tile's level when those
//! levels turn (a Sequencer in Low/Med/High).

use super::super::play_pages::{ActivePlayMode, PlayBank, PlayMode};
use super::super::{
    display_layer_index_from_y, DeviceInput, NativeRunner, RuntimeTransportState, GRID_HEIGHT,
    GRID_WIDTH, LAYER_COUNT,
};
use crate::protocol::RunnerMessage;

/// The index of tile `x`, `y`; none off the grid.
pub(super) fn grid_tile(x: usize, y: usize) -> Option<usize> {
    (x < GRID_WIDTH && y < GRID_HEIGHT).then_some(y * GRID_WIDTH + x)
}

impl NativeRunner {
    pub(super) fn handle_grid_press_input(
        &mut self,
        x: usize,
        y: usize,
    ) -> Result<Vec<RunnerMessage>, String> {
        if let Some(tile) = grid_tile(x, y) {
            self.display.ui.grid_held[tile] = true;
        }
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
            self.select_play_page_from_fn_grid(PlayBank::Musical, y)?;
        } else if self.display.ui.fn_held && x == 0 && !self.display.ui.shift_held {
            self.select_active_layer(display_layer_index_from_y(y))?;
            self.active_play_mode = ActivePlayMode::None;
            self.display.ui.layer_select_tile = Some((x, y));
        } else if self.display.ui.fn_held && x == GRID_WIDTH - 1 && !self.display.ui.shift_held {
            self.select_play_page_from_fn_grid(PlayBank::Technical, y)?;
        } else if self.display.ui.shift_held
            && !self.display.ui.fn_held
            && self.active_play_mode == ActivePlayMode::None
        {
            if !self.handle_param_mod_grid_press(x, y) {
                self.mark_grid_input_dirty(self.active_layer_index);
                self.take_grid_tile(x, y);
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
            self.take_grid_tile(x, y);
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
        if let Some(tile) = grid_tile(x, y) {
            self.display.ui.grid_held[tile] = false;
        }
        let layer_select = self.display.ui.layer_select_tile == Some((x, y));
        let fx_effects = if layer_select {
            self.display.ui.layer_select_tile = None;
            None
        } else {
            if self.xy.touch.active && self.play_live.xy_held_tile == Some((x, y)) {
                self.handle_play_xy_release();
            }
            if y == GRID_HEIGHT - 1 {
                self.release_bend_strip(x, std::time::Instant::now());
            }
            self.play_fx_release_effects(x, y)
        };
        self.release_fader_tile(x, y);
        // The release's own bookkeeping is done, so the layers that took the press let it up last.
        let mut messages = self.release_taken_tile(x, y)?;
        messages.extend(
            if layer_select
                && self.pending.presentation_deferred
                && self.transport.transport == RuntimeTransportState::Playing
            {
                self.messages_without_presentation()?
            } else if let Some(effects) = fx_effects.filter(|effects| !effects.is_empty()) {
                self.messages_with_effects(effects)?
            } else {
                self.messages_with_snapshot()?
            },
        );
        Ok(messages)
    }

    /// A Main turn while tiles are held, whatever view is open: turns the level of every held tile
    /// a layer whose levels turn took and shows the last one's; None, leaving Main its meaning,
    /// with none held, a modifier down or a popup open. Shift param mod has no latched state: it
    /// acts only while Shift is held, which this excludes.
    pub(super) fn turn_held_tiles(
        &mut self,
        input: &DeviceInput,
    ) -> Option<Result<Vec<RunnerMessage>, String>> {
        let DeviceInput::EncoderTurn { delta, id } = input else {
            return None;
        };
        let ui = &self.display.ui;
        if *delta == 0
            || id.as_deref().unwrap_or("main") != "main"
            || self.display.help_popup.is_some()
            || self.display.aux_mapping_peek_visible
            || ui.fn_held
            || ui.shift_held
            || ui.combined_modifier_held
        {
            return None;
        }
        let held = self.held_leveled_tiles(true);
        if held.is_empty() {
            return None;
        }
        Some(self.adjust_tiles(&held, *delta))
    }

    /// Each held tile, as layer and tile, whose press a layer whose tiles have levels took; with
    /// `turning`, only on layers whose levels Main turns.
    fn held_leveled_tiles(&self, turning: bool) -> Vec<(usize, usize)> {
        let ui = &self.display.ui;
        (0..LAYER_COUNT)
            .flat_map(|layer| (0..GRID_WIDTH * GRID_HEIGHT).map(move |tile| (layer, tile)))
            .filter(|(layer, tile)| ui.grid_held[*tile] && ui.grid_taken[*layer][*tile])
            .filter(|(layer, tile)| self.tile_level_label(*layer, *tile).is_some())
            .filter(|(layer, _)| !turning || self.layers[*layer].engine.state().tile_levels_turn())
            .collect()
    }

    fn tile_level_label(&self, layer: usize, tile: usize) -> Option<&'static str> {
        self.layers[layer]
            .engine
            .state()
            .tile_level_label(tile % GRID_WIDTH, tile / GRID_WIDTH)
    }

    fn adjust_tiles(
        &mut self,
        held: &[(usize, usize)],
        delta: i8,
    ) -> Result<Vec<RunnerMessage>, String> {
        let mut messages = Vec::new();
        for &(layer, tile) in held {
            let (x, y) = (tile % GRID_WIDTH, tile / GRID_WIDTH);
            self.mark_grid_input_dirty(layer);
            let result =
                self.layer_engine_input_result(layer, DeviceInput::GridAdjust { x, y, delta })?;
            messages.extend(self.layer_input_result_messages(layer, result)?);
        }
        if let (Some(&(layer, tile)), true) = (held.last(), delta != 0) {
            let label = self.tile_level_label(layer, tile).unwrap_or_default();
            let (x, y) = (tile % GRID_WIDTH + 1, tile / GRID_WIDTH + 1);
            self.show_toast(format!("Tile {x},{y}: {label}"));
        }
        if delta != 0 {
            messages.extend(self.messages_with_snapshot()?);
        }
        Ok(messages)
    }

    /// Who has the grid: the active layer, its Play page, and whether a grid assignment is on.
    pub(in crate::native_runner) fn grid_owner(&self) -> (usize, ActivePlayMode, bool) {
        (
            self.active_layer_index,
            self.active_play_mode,
            self.grid_assign.is_some(),
        )
    }

    /// Lets every held tile up on the layers that took its press, as its finger would, once a
    /// layer switch, a Play page or a grid assignment has taken the grid since it was `before`,
    /// with a snapshot that shows them let go; their finger-ups then end nothing.
    pub(in crate::native_runner) fn release_taken_tiles_since(
        &mut self,
        before: (usize, ActivePlayMode, bool),
    ) -> Result<Vec<RunnerMessage>, String> {
        let taken = (0..GRID_WIDTH * GRID_HEIGHT)
            .filter(|tile| self.display.ui.grid_taken.iter().any(|layer| layer[*tile]))
            .collect::<Vec<_>>();
        if taken.is_empty() || self.grid_owner() == before {
            return Ok(Vec::new());
        }
        // The grid taken from a held lit tile keeps it on, as a turn would.
        let leveled = self.held_leveled_tiles(false);
        let mut messages = self.adjust_tiles(&leveled, 0)?;
        for tile in taken {
            messages.extend(self.release_taken_tile(tile % GRID_WIDTH, tile / GRID_WIDTH)?);
        }
        messages.extend(self.messages_with_snapshot()?);
        Ok(messages)
    }

    /// Lets tile `x`, `y` up on only the layers that took its press, whichever layer or page has
    /// the grid now: their live keys of the tile end, then their behaviors get the finger-up.
    fn release_taken_tile(&mut self, x: usize, y: usize) -> Result<Vec<RunnerMessage>, String> {
        let layers = grid_tile(x, y)
            .map(|tile| {
                (0..LAYER_COUNT)
                    .filter(|layer| std::mem::take(&mut self.display.ui.grid_taken[*layer][tile]))
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        self.let_up_live_tile(x, y, &layers);
        let mut messages = Vec::new();
        for layer in layers {
            self.mark_grid_input_dirty(layer);
            let result =
                self.layer_engine_input_result(layer, DeviceInput::GridRelease { x, y })?;
            messages.extend(self.layer_input_result_messages(layer, result)?);
        }
        Ok(messages)
    }

    /// Lets up every pad and Notes In key down on a layer that records its presses, so the
    /// recording has their releases before its world starts over; a later finger-up or key-up
    /// ends nothing.
    pub(in crate::native_runner) fn end_recorded_presses(
        &mut self,
        layer: usize,
    ) -> Result<(), String> {
        if !self.layers[layer].engine.records_outside_notes() {
            return Ok(());
        }
        self.drain_layer_owned_notes(layer);
        for tile in 0..GRID_WIDTH * GRID_HEIGHT {
            if std::mem::take(&mut self.display.ui.grid_taken[layer][tile]) {
                let (x, y) = (tile % GRID_WIDTH, tile / GRID_WIDTH);
                self.layer_engine_input_result(layer, DeviceInput::GridRelease { x, y })?;
            }
        }
        Ok(())
    }

    /// Remembers that the active layer's engine took the press of tile `x`, `y`.
    fn take_grid_tile(&mut self, x: usize, y: usize) {
        if let Some(tile) = grid_tile(x, y) {
            self.display.ui.grid_taken[self.active_layer_index][tile] = true;
        }
    }

    fn mark_grid_input_dirty(&mut self, layer: usize) {
        if self.layers[layer].engine.behavior().records_presses() {
            self.mark_fast_autosave_dirty();
        } else {
            self.mark_config_dirty();
        }
    }
}
