use super::led_color::{trigger_gate_color, LedColor};
use super::play_control::MIX_MASTER_COLUMN;
use super::play_fx::presentation::play_fx_color;
use super::play_pages::{play_page_at, ActivePlayMode, PlayBank};
use super::{
    pan_marker_left_tile, play_fx_tile_id, NativeRunner, TriggerProbabilityMode, BUS_COUNT,
    GRID_HEIGHT, GRID_WIDTH, INSTRUMENT_COUNT, PLAY_FX_MAX_CONCURRENT,
};
use crate::native_runner::InstrumentType;

impl NativeRunner {
    pub(super) fn apply_fn_overlay(&self, leds: &mut [LedColor]) {
        if !self.display.ui.fn_held && !self.display.ui.combined_modifier_held {
            return;
        }
        if self.grid_assign.is_some() {
            return;
        }
        self.dim_fn_overlay(leds);
        self.paint_fn_layer_column(leds);
        self.paint_fn_page_column(
            leds,
            if self.display.ui.combined_modifier_held {
                PlayBank::Musical
            } else {
                PlayBank::Technical
            },
        );
    }

    pub(super) fn apply_play_mix_overlay(&self, leds: &mut [LedColor]) {
        self.dim_leds(leds, 4);
        if self.display.ui.shift_held {
            self.paint_play_mix_bus_view(leds);
            return;
        }
        for x in 0..INSTRUMENT_COUNT.min(GRID_WIDTH) {
            let instrument = self.instruments.get(x);
            let y = volume_row(instrument.map_or(0, |inst| inst.volume));
            let (toggle, marker) = if instrument.map(|inst| inst.kind) == Some(InstrumentType::None)
            {
                (LedColor::SYSTEM.dim(4), LedColor::SYSTEM.dim(4))
            } else if self.instrument_muted(x) {
                (LedColor::RED, LedColor::GREEN.dim(4))
            } else {
                (LedColor::GREEN, LedColor::GREEN)
            };
            self.set_display_led(leds, x, 0, toggle);
            if instrument.is_some_and(|inst| inst.kind.is_midi()) {
                for row in 1..GRID_HEIGHT {
                    self.set_display_led(leds, x, row, LedColor::BLACK);
                }
            } else {
                self.set_display_led(leds, x, y, marker);
            }
        }
    }

    fn paint_play_mix_bus_view(&self, leds: &mut [LedColor]) {
        for (index, bus) in self.fx_buses.iter().enumerate().take(BUS_COUNT) {
            let muted = self.bus_muted(index);
            let color = bus_color(index);
            let toggle = if muted {
                LedColor::RED
            } else {
                LedColor::GREEN
            };
            self.set_display_led(leds, index, 0, toggle);
            let marker = if muted { color.dim(4) } else { color };
            self.set_display_led(leds, index, volume_row(bus.volume_pct), marker);
        }
        self.set_display_led(
            leds,
            MIX_MASTER_COLUMN,
            volume_row(self.display.ui.master_volume),
            LedColor::WHITE,
        );
    }

    pub(super) fn apply_play_pan_overlay(&self, leds: &mut [LedColor]) {
        self.dim_leds(leds, 4);
        for y in 0..INSTRUMENT_COUNT.min(GRID_HEIGHT) {
            let Some(instrument) = self.instruments.get(y) else {
                continue;
            };
            if instrument.kind.is_midi() {
                for x in 0..GRID_WIDTH {
                    self.set_display_led(leds, x, y, LedColor::BLACK);
                }
                continue;
            }
            let (pan_pos, color) = self.play_pan_target(instrument);
            let left = pan_marker_left_tile(pan_pos);
            let value = if instrument.kind == InstrumentType::None {
                color.dim(4)
            } else {
                color
            };
            self.set_display_led(leds, left, y, value);
            self.set_display_led(leds, left + 1, y, value);
        }
    }

    pub(super) fn apply_play_fx_overlay(&self, leds: &mut [LedColor]) {
        self.dim_leds(leds, 4);
        for assignment in &self.play_fx_assignments {
            let id = play_fx_tile_id(assignment.x, assignment.y);
            let active = self
                .active_play_fx
                .iter()
                .any(|active| active.tile_id == id);
            let fx_type = assignment.config.fx_type.as_str();
            let same_type_active = self
                .active_play_fx
                .iter()
                .any(|active| active.fx_type == fx_type);
            let limited =
                !active && !same_type_active && self.active_play_fx.len() >= PLAY_FX_MAX_CONCURRENT;
            let color = play_fx_color(fx_type);
            self.set_display_led(
                leds,
                assignment.x,
                assignment.y,
                if active {
                    color.add_dim_white(70)
                } else if limited {
                    color.dim(5)
                } else {
                    color
                },
            );
        }
    }

    pub(super) fn apply_play_trigger_gate_overlay(&self, leds: &mut [LedColor]) {
        self.dim_leds(leds, 4);
        for (row, layer) in self
            .layers
            .iter()
            .map(|layer| &layer.link)
            .enumerate()
            .take(GRID_HEIGHT)
        {
            for (x, candidate) in TriggerProbabilityMode::ALL.into_iter().enumerate() {
                if self.layer_is_empty(row) {
                    self.set_display_led(leds, x, row, LedColor::BLACK);
                    continue;
                }
                let color = trigger_gate_color(candidate);
                self.set_display_led(
                    leds,
                    x,
                    row,
                    if layer.trigger_probability_mode == candidate {
                        color
                    } else {
                        color.dim(4)
                    },
                );
            }
        }
        for (x, mode) in TriggerProbabilityMode::ALL.into_iter().enumerate() {
            self.set_display_led(leds, x + 5, 0, trigger_gate_color(mode));
        }
    }

    pub(super) fn apply_play_xy_overlay(&self, leds: &mut [LedColor]) {
        self.dim_leds(leds, 4);
        let x =
            (self.xy.touch.display_x.clamp(0.0, 1.0) * (GRID_WIDTH - 1) as f32).round() as usize;
        let y =
            (self.xy.touch.display_y.clamp(0.0, 1.0) * (GRID_HEIGHT - 1) as f32).round() as usize;
        let color = if self.xy.touch.active || self.play_live.xy_latched {
            LedColor::WHITE
        } else if self.xy.release == "sample-hold" {
            LedColor::SYSTEM.dim(2)
        } else {
            LedColor::SYSTEM.dim(4)
        };
        self.set_display_led(leds, x, y, color);
    }

    pub(super) fn param_mod_overlay_ready(&self) -> bool {
        self.display.ui.shift_held
            && !self.display.ui.fn_held
            && self.active_play_mode == ActivePlayMode::None
            && self.grid_assign.is_none()
    }

    fn dim_fn_overlay(&self, leds: &mut [LedColor]) {
        for tile in leds.iter_mut() {
            *tile = LedColor::BLACK;
        }
    }

    fn paint_fn_layer_column(&self, leds: &mut [LedColor]) {
        for row in 0..GRID_HEIGHT {
            let configured = self
                .layers
                .get(row)
                .is_some_and(|layer| layer.behavior_id != "none");
            let gated = self
                .layers
                .get(row)
                .map(|layer| &layer.link)
                .is_some_and(|layer| {
                    layer.trigger_probability_mode == TriggerProbabilityMode::Zero
                });
            let silent = if self.transport.layer_clocks[row].paused() {
                Some(LedColor::RED)
            } else {
                gated.then_some(LedColor::MAGENTA)
            };
            let color = fn_layer_color(
                configured,
                row == self.active_layer_index,
                self.active_play_mode != ActivePlayMode::None,
                silent,
            );
            self.set_display_led(leds, 0, row, color);
        }
    }

    fn paint_fn_page_column(&self, leds: &mut [LedColor], bank: PlayBank) {
        for row in 0..GRID_HEIGHT {
            let color = match play_page_at(bank, row) {
                Some(mode) if self.active_play_mode == ActivePlayMode::Page(mode) => {
                    LedColor::GREEN
                }
                Some(_) => LedColor::YELLOW.dim(4),
                None => LedColor::SYSTEM.dim(8),
            };
            self.set_display_led(leds, GRID_WIDTH - 1, row, color);
        }
    }
}

/// A layer's tile, in `silent`'s color when it is paused or gated.
fn fn_layer_color(
    configured: bool,
    active: bool,
    play_active: bool,
    silent: Option<LedColor>,
) -> LedColor {
    let lit = if play_active { configured } else { active };
    match (lit, configured, silent) {
        (true, _, silent) => silent.unwrap_or(LedColor::BLUE),
        (false, true, silent) => silent.unwrap_or(LedColor::GREEN).dim(4),
        (false, false, _) => LedColor::SYSTEM.dim(8),
    }
}

/// The Pan page's bus colors.
fn bus_color(index: usize) -> LedColor {
    match index {
        0 => LedColor::MAGENTA,
        1 => LedColor::BLUE,
        2 => LedColor::GREEN,
        _ => LedColor::YELLOW,
    }
}

/// Mix marker row for a volume, clamped to rows 1..7 above the mute row.
fn volume_row(volume: u8) -> usize {
    ((f32::from(volume.min(100)) / 100.0) * (GRID_HEIGHT - 1) as f32)
        .round()
        .max(1.0) as usize
}
