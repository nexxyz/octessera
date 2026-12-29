//! The Launch page. Columns 1 to 7 have a grid row per layer: Pause, then Restart, or with Shift Sync,
//! each for the layer, its behavior and its scan, then its Scan Dir. Column 8 is for the whole page:
//! All at the top, which held makes a press act on every layer, and Launch At at the bottom. A tile
//! whose press waits blinks in the color it will show.

use super::super::algorithm::LayerClock;
use super::super::launch::{Landed, LaunchAction, LaunchAt, PartAction, LAUNCH_AT_KEY};
use super::super::led_color::LedColor;
use super::super::{NativeRunner, ScanDirection, GRID_HEIGHT, GRID_WIDTH};
use super::{ActivePlayMode, PlayMode};

const SHIFTED_COLUMNS: std::ops::Range<usize> = 3..6;
const SCAN_DIR_COLUMN: usize = 6;
const PAGE_COLUMN: usize = GRID_WIDTH - 1;
pub(in crate::native_runner) const LAUNCH_ALL_TILE: (usize, usize) = (PAGE_COLUMN, GRID_HEIGHT - 1);

/// The action of the tile in column `x`, with Shift or without.
fn column_action(x: usize, shift: bool) -> Option<LaunchAction> {
    let shifted = shift && SHIFTED_COLUMNS.contains(&x);
    (x < SCAN_DIR_COLUMN).then(|| LaunchAction::ALL[if shifted { x + 3 } else { x }])
}

impl NativeRunner {
    pub(in crate::native_runner) fn handle_play_launch_press(&mut self, x: usize, y: usize) {
        if x == PAGE_COLUMN {
            self.play_live.launch_all |= (x, y) == LAUNCH_ALL_TILE;
            if let Some(at) = LaunchAt::ALL.get(y) {
                self.pick_launch_at(*at);
            }
            return;
        }
        let shift = self.display.ui.shift_held;
        let all = self.play_live.launch_all;
        if self.layer_is_empty(y) || shift && x < SHIFTED_COLUMNS.start {
            return;
        }
        let pressed = match column_action(x, shift) {
            Some(action) => self.press_launch(action, y, all),
            None => self.press_scan_direction(y, shift, all),
        };
        if let Err(error) = pressed {
            self.show_toast(error);
        }
    }

    fn pick_launch_at(&mut self, at: LaunchAt) {
        self.menu
            .set_enum_value_for_key(LAUNCH_AT_KEY, at.wire_name());
        if self.dispatch_play_menu_key(LAUNCH_AT_KEY) {
            self.show_toast(format!("Launch at {}", at.wire_name()));
        }
    }

    /// Goes one Scan Dir on, or `back`, from the one that waits, else from the one that plays, which
    /// takes a waiting one back. With `all` every layer that scans goes where the pressed one does.
    fn press_scan_direction(
        &mut self,
        pressed: usize,
        back: bool,
        all: bool,
    ) -> Result<(), String> {
        if !self.layer_scans(pressed) {
            self.show_toast(format!("L{} not scanning", pressed + 1));
            return Ok(());
        }
        let playing = self.layers[pressed].link.scan_direction;
        let from = self.waiting_scan_direction(pressed).unwrap_or(playing);
        let directions = ScanDirection::ALL;
        let at = directions.iter().position(|one| *one == from).unwrap_or(0);
        let step = if back { directions.len() - 1 } else { 1 };
        let to = directions[(at + step) % directions.len()];
        let mut landed = Landed::default();
        for layer in (0..GRID_HEIGHT).filter(|layer| *layer == pressed || all) {
            if !self.layer_has_part(layer, LayerClock::Line) {
                continue;
            }
            if to != playing && self.layers[layer].link.scan_direction != to {
                self.press_part(layer, LayerClock::Line, PartAction::Turn(to), &mut landed)?;
            } else if let Some(waiting) = self.waiting_scan_direction(layer) {
                self.take_press_back(layer, LayerClock::Line, PartAction::Turn(waiting));
            }
            self.keep_missing_line_along(layer);
        }
        self.toast_press(pressed, all, to == playing, landed);
        Ok(())
    }

    /// The Scan Dir layer `index` goes to at Launch At, if one waits.
    fn waiting_scan_direction(&self, index: usize) -> Option<ScanDirection> {
        match self.waiting_action(index, LayerClock::Line)? {
            PartAction::Turn(direction) => Some(direction),
            _ => None,
        }
    }

    /// Whether the page in view shows a tile that waits.
    pub(in crate::native_runner) fn shows_blinking_tile(&self) -> bool {
        let page = self.active_play_mode;
        [PlayMode::Launch, PlayMode::Rate]
            .map(ActivePlayMode::Page)
            .contains(&page)
            && (0..GRID_HEIGHT).any(|index| {
                !self.layer_is_empty(index) && self.play_live.waiting_presses[index] != [None; 2]
            })
    }

    /// `lit`, or while its tile waits `lit` and dark in turn.
    pub(in crate::native_runner) fn blinking(&self, lit: LedColor) -> LedColor {
        let transients = &self.display.transients;
        if transients.blink_is_lit(transients.now()) {
            lit
        } else {
            LedColor::BLACK
        }
    }

    pub(in crate::native_runner) fn apply_play_launch_overlay(&self, leds: &mut [LedColor]) {
        for layer in 0..GRID_HEIGHT {
            for x in 0..SCAN_DIR_COLUMN {
                let action = LaunchAction::ALL[x];
                let color = match self.launch_applies(action, layer) {
                    true if SHIFTED_COLUMNS.contains(&x) => self.restart_tile_color(x, layer),
                    true => self.pause_tile_color(action, layer),
                    false => LedColor::BLACK,
                };
                self.set_display_led(leds, x, layer, color);
            }
            let color = match self.waiting_scan_direction(layer) {
                _ if !self.layer_has_part(layer, LayerClock::Line) => LedColor::BLACK,
                Some(waiting) => self.blinking(scan_direction_color(waiting)),
                None => scan_direction_color(self.layers[layer].link.scan_direction),
            };
            self.set_display_led(leds, SCAN_DIR_COLUMN, layer, color);
            let lit = match LaunchAt::ALL.get(layer) {
                Some(at) => Some(*at == self.launch_at),
                None => (layer == LAUNCH_ALL_TILE.1).then_some(self.play_live.launch_all),
            };
            let color = match lit {
                Some(true) => LedColor::GREEN,
                Some(false) => LedColor::GREEN.dim(5),
                None => LedColor::BLACK,
            };
            self.set_display_led(leds, PAGE_COLUMN, layer, color);
        }
    }

    /// Red while what it pauses is paused, else green.
    fn pause_tile_color(&self, action: LaunchAction, layer: usize) -> LedColor {
        let color = match self.launch_pauses(action, layer, true) {
            true => LedColor::RED,
            false => LedColor::GREEN,
        };
        if self.launch_waits(action, layer) {
            self.blinking(color)
        } else {
            color
        }
    }

    /// Yellow while what it restarts is out of time. Blinks white for a restart, yellow for a sync.
    fn restart_tile_color(&self, x: usize, layer: usize) -> LedColor {
        let waits =
            |shift| column_action(x, shift).is_some_and(|action| self.launch_waits(action, layer));
        if waits(false) {
            self.blinking(LedColor::WHITE)
        } else if waits(true) {
            self.blinking(LedColor::YELLOW)
        } else if self.launch_is_out_of_time(LaunchAction::ALL[x], layer) {
            LedColor::YELLOW
        } else {
            LedColor::WHITE.dim(3)
        }
    }
}

fn scan_direction_color(direction: ScanDirection) -> LedColor {
    match direction {
        ScanDirection::Forward => LedColor::BLUE,
        ScanDirection::Reverse => LedColor::MAGENTA,
        ScanDirection::PingPong => LedColor::WHITE,
    }
}
