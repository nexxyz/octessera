//! The Launch page: a grid row per layer with its five actions, then Link's Scan Dir. A tile whose
//! press waits blinks in the color it will show.

use super::super::launch::LaunchAction;
use super::super::led_color::LedColor;
use super::super::{NativeRunner, ScanDirection, GRID_HEIGHT};
use super::{ActivePlayMode, PlayMode};

const SCAN_DIR_COLUMN: usize = LaunchAction::ALL.len();

impl NativeRunner {
    /// A press acts on its layer, with Shift held on every layer it applies to.
    pub(in crate::native_runner) fn handle_play_launch_press(&mut self, x: usize, y: usize) {
        let layer = y.min(GRID_HEIGHT - 1);
        let all = self.display.ui.shift_held;
        if self.layer_is_empty(layer) {
            return;
        }
        let Some(action) = LaunchAction::ALL.get(x).copied() else {
            if let Some(direction) = ScanDirection::ALL.get(x - SCAN_DIR_COLUMN) {
                self.press_scan_direction(layer, *direction, all);
            }
            return;
        };
        if !self.launch_applies(action, layer) {
            self.show_toast(format!("L{}: not scanning", layer + 1));
            return;
        }
        if let Err(error) = self.press_launch(action, layer, all) {
            self.show_toast(error);
        }
    }

    /// Sets Link's Scan Dir as its menu row does, but at Launch At. The waiting direction, or the
    /// one that plays, takes a waiting one back.
    fn press_scan_direction(&mut self, pressed: usize, direction: ScanDirection, all: bool) {
        if !self.layer_is_scanning(pressed) {
            self.show_toast(format!("L{}: not scanning", pressed + 1));
            return;
        }
        let takes_back = self.waiting_scan_direction(pressed).is_some_and(|waiting| {
            [waiting, self.layers[pressed].link.scan_direction].contains(&direction)
        });
        self.play_live.scan_edits_at_launch = true;
        let mut applied = true;
        for layer in (0..GRID_HEIGHT).filter(|layer| *layer == pressed || all) {
            if self.layer_is_empty(layer) || !self.layer_is_scanning(layer) {
                continue;
            }
            let playing = self.layers[layer].link.scan_direction;
            let to = if takes_back { playing } else { direction };
            if self.waiting_scan_direction(layer).unwrap_or(playing) != to {
                let key = format!("layers.{layer}.link.scanDirection");
                self.menu.set_enum_value_for_key(&key, to.wire_name());
                applied &= self.dispatch_play_menu_key(&key);
            }
        }
        self.play_live.scan_edits_at_launch = false;
        if !applied {
            return;
        }
        if takes_back || self.waiting_scan_direction(pressed).is_some() {
            self.toast_waiting(pressed, all, takes_back, Some(self.launch_at));
            return;
        }
        let who = match all {
            true => "All".into(),
            false => format!("L{}", pressed + 1),
        };
        self.show_toast(format!("{who} dir {}", direction_label(direction)));
    }

    /// The Scan Dir layer `index` goes to once it lands, if another one plays until then.
    fn waiting_scan_direction(&self, index: usize) -> Option<ScanDirection> {
        let layer = &self.layers[index];
        let set = layer.link_as_set().scan_direction;
        (set != layer.link.scan_direction).then_some(set)
    }

    /// Whether the page in view shows a tile that waits.
    pub(in crate::native_runner) fn shows_blinking_tile(&self) -> bool {
        let ActivePlayMode::Page(page @ (PlayMode::Launch | PlayMode::Rate)) =
            self.active_play_mode
        else {
            return false;
        };
        let mut layers = (0..GRID_HEIGHT).filter(|index| !self.layer_is_empty(*index));
        layers.any(|index| match page {
            PlayMode::Rate => self.rate_tile_waits(index),
            _ => {
                let waiting = self.play_live.launch[index].waiting;
                LaunchAction::ALL
                    .into_iter()
                    .any(|one| waiting.holds(one) && self.launch_applies(one, index))
                    || self.layer_is_scanning(index) && self.waiting_scan_direction(index).is_some()
            }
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
            for (x, action) in LaunchAction::ALL.into_iter().enumerate() {
                let color = if self.launch_applies(action, layer) {
                    self.launch_tile_color(action, layer)
                } else {
                    LedColor::BLACK
                };
                self.set_display_led(leds, x, layer, color);
            }
            let scans = !self.layer_is_empty(layer) && self.layer_is_scanning(layer);
            for (x, direction) in ScanDirection::ALL.into_iter().enumerate() {
                let color = if !scans {
                    LedColor::BLACK
                } else if self.waiting_scan_direction(layer) == Some(direction) {
                    self.blinking(LedColor::WHITE)
                } else if self.layers[layer].link.scan_direction == direction {
                    LedColor::WHITE
                } else {
                    LedColor::WHITE.dim(5)
                };
                self.set_display_led(leds, SCAN_DIR_COLUMN + x, layer, color);
            }
        }
    }

    fn launch_tile_color(&self, action: LaunchAction, layer: usize) -> LedColor {
        let state = self.play_live.launch[layer];
        let waits = state.waiting.holds(action);
        let color = match action {
            LaunchAction::Pause if state.waiting.pause.unwrap_or(state.paused) => LedColor::RED,
            LaunchAction::Pause => LedColor::GREEN,
            LaunchAction::Launch | LaunchAction::RestartScan if waits => LedColor::WHITE,
            LaunchAction::Launch | LaunchAction::RestartScan => LedColor::WHITE.dim(3),
            LaunchAction::Freeze if waits || state.frozen => LedColor::BLUE,
            LaunchAction::Freeze => LedColor::BLUE.dim(4),
            LaunchAction::Sync if waits || !self.layer_is_in_time(layer) => LedColor::YELLOW,
            LaunchAction::Sync => LedColor::YELLOW.dim(4),
        };
        if waits {
            self.blinking(color)
        } else {
            color
        }
    }
}

fn direction_label(direction: ScanDirection) -> &'static str {
    match direction {
        ScanDirection::Forward => "forward",
        ScanDirection::Reverse => "reverse",
        ScanDirection::PingPong => "ping-pong",
    }
}
