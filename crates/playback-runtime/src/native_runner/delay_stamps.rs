//! A layer's Delay Stamps: four Delay/Retrig settings, each tile carrying one of them or none.
//! Every event a tile plays (On, Hold, Off) waits for its stamp's Delay, a fraction of the layer's
//! step, and its Retrig splits the rest of the step after it into even hits; an event that comes
//! from no tile plays at once.

use super::led_color::LedColor;
use super::{LinkDto, NativeLinkLayer, NativeRunner, GRID_HEIGHT, GRID_WIDTH};
use crate::timing_units::LinkDelay;
use platform_core::TileTriggerIntent;

pub(super) const DELAY_STAMP_COUNT: usize = 4;
pub(crate) const MAX_RETRIGGER_COUNT: u8 = 8;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct DelayStamp {
    pub(crate) delay: LinkDelay,
    pub(crate) retrigger_count: u8,
}

/// Each tile's stamp, row-major from the lower left: 0 is none, 1..=4 a stamp.
pub(crate) type DelayStampTiles = [u8; GRID_WIDTH * GRID_HEIGHT];

pub(super) const NO_DELAY_STAMP_TILES: DelayStampTiles = [0; GRID_WIDTH * GRID_HEIGHT];

impl NativeLinkLayer {
    /// The stamp tile `x`, `y` carries: 0 for none or a tile off the grid.
    pub(super) fn tile_delay_stamp(&self, x: usize, y: usize) -> u8 {
        if x >= GRID_WIDTH || y >= GRID_HEIGHT {
            return 0;
        }
        self.delay_stamp_tiles[y * GRID_WIDTH + x]
    }

    pub(super) fn intent_stamp(&self, intent: Option<&TileTriggerIntent>) -> u8 {
        intent.map_or(0, |intent| self.tile_delay_stamp(intent.x, intent.y))
    }

    /// The timing of stamp `stamp`: none plays at once.
    pub(super) fn stamp_timing(&self, stamp: u8) -> DelayStamp {
        usize::from(stamp)
            .checked_sub(1)
            .and_then(|index| self.delay_stamps.get(index))
            .copied()
            .unwrap_or_default()
    }

    pub(super) fn apply_delay_stamp_tiles_payload(&mut self, payload: &LinkDto) {
        if let Some(tiles) = &payload.delay_stamp_tiles {
            for (tile, saved) in self.delay_stamp_tiles.iter_mut().zip(tiles) {
                *tile = (*saved).min(DELAY_STAMP_COUNT as u8);
            }
        }
    }
}

/// The grid colors of stamps 1..=4 while Delay Stamps > Assign paints them; none stays dark.
const STAMP_COLORS: [LedColor; DELAY_STAMP_COUNT] = [
    LedColor::BLUE,
    LedColor::MAGENTA,
    LedColor::YELLOW,
    LedColor::GREEN,
];

impl NativeRunner {
    /// A press steps the tile through none and stamps 1..=4; Shift stamps its row and Shift+Fn
    /// its column with the pressed tile's next stamp, as Trigger Prob. > Assign does.
    pub(super) fn handle_delay_stamp_grid_press(&mut self, layer_index: usize, x: usize, y: usize) {
        let (tiles, line) = self.stamp_line_tiles(x, y);
        let Some(link) = self
            .layers
            .get_mut(layer_index)
            .map(|layer| &mut layer.link)
        else {
            return;
        };
        if tiles.is_empty() {
            return;
        }
        let next = (link.tile_delay_stamp(x, y) + 1) % (DELAY_STAMP_COUNT as u8 + 1);
        for (x, y) in tiles {
            link.delay_stamp_tiles[y * GRID_WIDTH + x] = next;
        }
        self.mark_config_dirty();
        self.show_stamp_toast(next == 0, line, None, format!("Stamp {next}"));
    }

    /// Relabels the layer's stamp groups with their values after an edit or binding moves one.
    pub(super) fn show_delay_stamp_values(&mut self, layer_index: usize) {
        let Some(link) = self.layers.get(layer_index).map(|layer| &layer.link) else {
            return;
        };
        for (stamp, timing) in link.delay_stamps.into_iter().enumerate() {
            self.menu.replace_group_label_containing_direct_key(
                &format!("layers.{layer_index}.link.delayStamps.{stamp}.delay"),
                &crate::native_menu::delay_stamp_group_label(stamp, &timing),
            );
        }
    }

    pub(super) fn apply_delay_stamp_overlay(&self, layer_index: usize, leds: &mut [LedColor]) {
        self.fill_leds(leds, LedColor::BLACK);
        let Some(link) = self.layers.get(layer_index).map(|layer| &layer.link) else {
            return;
        };
        for y in 0..GRID_HEIGHT {
            for x in 0..GRID_WIDTH {
                if let Some(color) = usize::from(link.tile_delay_stamp(x, y))
                    .checked_sub(1)
                    .and_then(|stamp| STAMP_COLORS.get(stamp))
                {
                    self.set_display_led(leds, x, y, *color);
                }
            }
        }
    }
}

#[cfg(test)]
impl NativeLinkLayer {
    /// Gives stamp `stamp` (1..=4) a Delay, by its wire name, and a Retrig.
    pub(super) fn set_stamp(&mut self, stamp: u8, delay: &str, retrigger_count: u8) {
        self.delay_stamps[usize::from(stamp) - 1] = DelayStamp {
            delay: LinkDelay::from_wire_name(delay).expect("a Link Delay"),
            retrigger_count,
        };
    }

    pub(super) fn paint_tile(&mut self, x: usize, y: usize, stamp: u8) {
        self.delay_stamp_tiles[y * GRID_WIDTH + x] = stamp;
    }

    /// Stamp 1 with this Delay and Retrig on every tile, as a 0.8.15 patch's On timing loads.
    pub(super) fn stamp_every_tile(&mut self, delay: &str, retrigger_count: u8) {
        self.set_stamp(1, delay, retrigger_count);
        self.delay_stamp_tiles = [1; GRID_WIDTH * GRID_HEIGHT];
    }
}
