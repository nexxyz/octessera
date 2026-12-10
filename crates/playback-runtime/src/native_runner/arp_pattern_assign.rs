//! Arp > Pattern > Assign: the grid shows the layer's Custom pattern, a column per step and a row
//! per scale degree, degree 1 at the bottom, and a press edits the step of its column.

use super::led_color::LedColor;
use super::{ArpMode, NativeRunner, StepVariant, GRID_HEIGHT, GRID_WIDTH};

/// Green as it is, blue an octave up, yellow a semitone down, magenta both.
fn variant_color(variant: StepVariant) -> LedColor {
    match variant {
        StepVariant::Note => LedColor::GREEN,
        StepVariant::Octave => LedColor::BLUE,
        StepVariant::Flat => LedColor::YELLOW,
        StepVariant::FlatOctave => LedColor::MAGENTA,
    }
}

impl NativeRunner {
    /// A press on a step's tile steps it through its variants and then a rest; on another row it
    /// moves the step there, as it is. Shift does the pressed row's tile in every step, as the
    /// other assignments do a row; Shift+Fn's column is the pressed tile alone, a step holding
    /// one note.
    pub(super) fn handle_arp_pattern_grid_press(&mut self, layer_index: usize, x: usize, y: usize) {
        let (tiles, _) = self.stamp_line_tiles(x, y);
        let Some(pattern) = self
            .layers
            .get_mut(layer_index)
            .map(|layer| &mut layer.link.arp.pattern)
        else {
            return;
        };
        if tiles.is_empty() {
            return;
        }
        let next = pattern.tapped(x, y as u8 + 1);
        for (column, _) in tiles.into_iter().filter(|(_, row)| *row == y) {
            pattern.steps[column] = next;
        }
        self.mark_config_dirty();
    }

    /// Each step's tile in its variant's color, dimmed past Length, and while the layer's Custom
    /// Arp plays, the step it played last as a lit column with its tile white.
    pub(super) fn apply_arp_pattern_overlay(&self, layer_index: usize, leds: &mut [LedColor]) {
        self.fill_leds(leds, LedColor::BLACK);
        let Some(arp) = self.layers.get(layer_index).map(|layer| &layer.link.arp) else {
            return;
        };
        let pattern = &arp.pattern;
        for (column, step) in pattern.steps.iter().enumerate().take(GRID_WIDTH) {
            if let Some(step) = step {
                let color = variant_color(step.variant);
                let color = if column < usize::from(pattern.length) {
                    color
                } else {
                    color.dim(3)
                };
                self.set_display_led(leds, column, usize::from(step.degree - 1), color);
            }
        }
        let playing = (arp.mode == ArpMode::Custom)
            .then(|| {
                self.link_arp.pools[layer_index]
                    .iter()
                    .filter(|pool| !pool.keys.is_empty())
                    .find_map(|pool| pool.step)
            })
            .flatten();
        let Some(column) = playing else {
            return;
        };
        for row in 0..GRID_HEIGHT {
            let index = super::grid_coords::display_index(column, row);
            if let Some(tile) = leds.get_mut(index) {
                *tile = tile.add_dim_white(24);
            }
        }
        if let Some(step) = pattern.steps[column] {
            self.set_display_led(leds, column, usize::from(step.degree - 1), LedColor::WHITE);
        }
    }
}
