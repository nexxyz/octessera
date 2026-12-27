use super::grid_assign::GridAssign;
use super::led_color::LedColor;
use super::pad::Pad;
use super::play_pages::{ActivePlayMode, PlayMode};
use super::{
    display_index, DisplayTransientPresentation, NativeInstrumentSlot, NativeParamBinding,
    NativeRunner, TileProbability, GRID_HEIGHT, GRID_WIDTH,
};
use platform_core::palette;

impl NativeRunner {
    pub(super) fn apply_play_overlay(
        &self,
        leds: &mut [LedColor],
        transient: DisplayTransientPresentation,
    ) {
        let mode = match (&self.grid_assign, self.active_play_mode) {
            (Some(GridAssign::PlayFx), _) => PlayMode::Fx,
            (Some(GridAssign::FaderTiles), _) => PlayMode::Faders,
            (_, ActivePlayMode::Page(mode)) => mode,
            (_, ActivePlayMode::None) => return,
        };
        match mode {
            PlayMode::Mix => self.apply_play_mix_overlay(leds),
            PlayMode::Pan => self.apply_play_pan_overlay(leds),
            PlayMode::Route => self.apply_play_route_overlay(leds),
            PlayMode::Tempo => self.apply_play_tempo_overlay(leds, transient),
            PlayMode::Lfo => self.apply_play_lfo_overlay(leds),
            PlayMode::Faders => self.apply_play_faders_overlay(leds),
            PlayMode::Fx => self.apply_play_fx_overlay(leds),
            PlayMode::TriggerGate => self.apply_play_trigger_gate_overlay(leds),
            PlayMode::Launch => self.apply_play_launch_overlay(leds),
            PlayMode::Transpose => self.apply_play_transpose_overlay(leds),
            PlayMode::Rate => self.apply_play_rate_overlay(leds),
            PlayMode::Xy => self.apply_play_xy_overlay(leds),
        }
    }

    pub(super) fn apply_sample_assignment_overlay(
        &self,
        instrument_slot: usize,
        selected_sample_slot: usize,
        leds: &mut [LedColor],
    ) {
        self.fill_leds(leds, LedColor::BLACK);
        let Some(instrument) = self.instruments.get(instrument_slot) else {
            return;
        };
        for assignment in &instrument.sample_assignments {
            let color = if assignment.voice == selected_sample_slot {
                stamp_level_color(assignment.level.as_deref())
            } else {
                LedColor::SYSTEM.dim(3)
            };
            self.set_pad_led(leds, assignment.pad, color);
        }
    }

    pub(super) fn apply_drum_assignment_overlay(
        &self,
        slot: usize,
        selected_voice: u8,
        leds: &mut [LedColor],
    ) {
        self.fill_leds(leds, LedColor::BLACK);
        let Some(instrument) = self.instruments.get(slot) else {
            return;
        };
        for assignment in &instrument.drum_pads.assignments {
            let color = if usize::from(selected_voice) == assignment.voice {
                LedColor::WHITE
            } else {
                LedColor::WHITE.dim(3)
            };
            self.set_pad_led(leds, assignment.pad, color);
        }
    }

    pub(super) fn apply_trigger_probability_overlay(
        &self,
        layer_index: usize,
        leds: &mut [LedColor],
    ) {
        self.fill_leds(leds, LedColor::BLACK);
        let Some(map) = self
            .layers
            .get(layer_index)
            .map(|layer| &layer.trigger_probability_map)
        else {
            return;
        };
        for y in 0..GRID_HEIGHT {
            for x in 0..GRID_WIDTH {
                let color = match map[y * GRID_WIDTH + x] {
                    TileProbability::Low => LedColor::from_rgb(palette::LEVEL_LOW),
                    TileProbability::High => LedColor::from_rgb(palette::LEVEL_MEDIUM),
                    TileProbability::Full => LedColor::from_rgb(palette::LEVEL_HIGH),
                    TileProbability::Zero => LedColor::BLACK,
                };
                self.set_display_led(leds, x, y, color);
            }
        }
    }

    pub(super) fn apply_param_mod_overlay(&self, leds: &mut [LedColor]) {
        if !self.param_mod_overlay_ready() {
            return;
        }
        let Some(highlighted) = self.current_layer_param_binding() else {
            return;
        };
        let Some(param_mods) = self
            .layers
            .get(self.active_layer_index)
            .map(|layer| &layer.param_mods)
        else {
            return;
        };
        let lane = LedColor::SYSTEM.dim(8);
        for x in 0..GRID_WIDTH {
            self.set_display_led(leds, x, 0, lane);
            self.set_display_led(leds, x, 1, lane);
        }
        for y in 0..GRID_HEIGHT {
            self.set_display_led(leds, 0, y, lane);
            self.set_display_led(leds, 1, y, lane);
        }
        if let Some(binding) = param_mods.x.first().and_then(Option::as_ref) {
            self.paint_param_mod_axis_slot(leds, binding, &highlighted.key, "x", 0);
        }
        if let Some(binding) = param_mods.x.get(1).and_then(Option::as_ref) {
            self.paint_param_mod_axis_slot(leds, binding, &highlighted.key, "x", 1);
        }
        if let Some(binding) = param_mods.y.first().and_then(Option::as_ref) {
            self.paint_param_mod_axis_slot(leds, binding, &highlighted.key, "y", 0);
        }
        if let Some(binding) = param_mods.y.get(1).and_then(Option::as_ref) {
            self.paint_param_mod_axis_slot(leds, binding, &highlighted.key, "y", 1);
        }
        self.set_display_led(leds, 0, 0, LedColor::WHITE);
        self.set_display_led(leds, 1, 1, LedColor::WHITE);
    }

    fn paint_param_mod_axis_slot(
        &self,
        leds: &mut [LedColor],
        binding: &NativeParamBinding,
        highlighted_key: &str,
        axis: &str,
        slot: usize,
    ) {
        let color = if binding.invert {
            LedColor::MAGENTA
        } else {
            LedColor::GREEN
        };
        let color = if binding.key == highlighted_key {
            color
        } else {
            color.dim(3)
        };
        if axis == "x" {
            for x in 0..GRID_WIDTH {
                self.set_display_led(leds, x, slot, color);
            }
        } else {
            for y in 0..GRID_HEIGHT {
                self.set_display_led(leds, slot, y, color);
            }
        }
    }

    pub(super) fn apply_scan_progress_overlay(&self, leds: &mut [LedColor]) {
        for tile in self.active_engine().shown_scan_line() {
            self.add_scan_overlay_led(leds, tile % GRID_WIDTH, tile / GRID_WIDTH);
        }
    }

    fn add_scan_overlay_led(&self, leds: &mut [LedColor], x: usize, y: usize) {
        if x >= GRID_WIDTH || y >= GRID_HEIGHT {
            return;
        }
        let index = display_index(x, y);
        if let Some(tile) = leds.get_mut(index) {
            *tile = tile.add_dim_white(24);
        }
    }

    /// Lights `pad` on the tile that plays it.
    pub(super) fn set_pad_led(&self, leds: &mut [LedColor], pad: Pad, value: LedColor) {
        let (x, y) = pad.tile();
        self.set_display_led(leds, x, y, value);
    }

    pub(super) fn set_display_led(
        &self,
        leds: &mut [LedColor],
        x: usize,
        y: usize,
        value: LedColor,
    ) {
        if x >= GRID_WIDTH || y >= GRID_HEIGHT {
            return;
        }
        let index = display_index(x, y);
        if let Some(tile) = leds.get_mut(index) {
            *tile = value;
        }
    }

    pub(super) fn fill_leds(&self, leds: &mut [LedColor], value: LedColor) {
        for tile in leds.iter_mut() {
            *tile = value;
        }
    }

    pub(super) fn dim_leds(&self, leds: &mut [LedColor], divisor: u8) {
        for tile in leds.iter_mut() {
            *tile = tile.dim(divisor);
        }
    }

    pub(super) fn play_pan_target(&self, instrument: &NativeInstrumentSlot) -> (u8, LedColor) {
        if let Some(bus_index) = instrument.route.bus_index() {
            let pan = self
                .fx_buses
                .get(bus_index)
                .map(|bus| bus.pan_pos)
                .unwrap_or(instrument.pan_pos);
            let color = match bus_index {
                0 => LedColor::MAGENTA,
                1 => LedColor::BLUE,
                2 => LedColor::GREEN,
                3 => LedColor::YELLOW,
                _ => LedColor::WHITE,
            };
            return (pan, color);
        }
        (instrument.pan_pos, LedColor::WHITE)
    }
}

/// The grid color of a stamp's saved level while assigning, on the probability map's
/// soft-to-strong ramp: green Low, yellow Medium, magenta High, gray Base.
fn stamp_level_color(level: Option<&str>) -> LedColor {
    match level {
        Some("low") => LedColor::from_rgb(palette::LEVEL_LOW),
        Some("medium") => LedColor::from_rgb(palette::LEVEL_MEDIUM),
        Some("high") => LedColor::from_rgb(palette::LEVEL_HIGH),
        _ => LedColor::SYSTEM,
    }
}
