use super::super::algorithm::LayerClock;
use super::super::launch::{Landed, LaunchAction, PartAction};
use super::super::led_color::LedColor;
use super::super::{NativeRunner, GRID_HEIGHT, GRID_WIDTH};
use crate::timing_units::{note_unit_from_pulses, note_unit_to_pulses};

const RATE_COLUMNS: [&str; GRID_WIDTH] =
    ["1/32", "1/16T", "1/16", "1/8T", "1/8", "1/4T", "1/4", "1/2"];

impl NativeRunner {
    /// The plain view sets Build Step Rate, the Shift view Link Scan Unit, both at Launch At, or
    /// takes back the rate that waits. The lit tile syncs the part whose rate it shows.
    pub(in crate::native_runner) fn handle_play_rate_press(&mut self, x: usize, y: usize) {
        let layer = y.min(GRID_HEIGHT - 1);
        if self.layer_is_empty(layer) {
            return;
        }
        let clock = self.rate_view_clock();
        if clock == LayerClock::Line && !self.layer_scans(layer) {
            self.show_toast(format!("L{} not scanning", layer + 1));
            return;
        }
        let pressed = RATE_COLUMNS[x.min(GRID_WIDTH - 1)];
        let rate = PartAction::Rate(note_unit_to_pulses(pressed));
        let takes_back = self.waiting_action(layer, clock) == Some(rate);
        let answered = if !takes_back && pressed == self.playing_rate(layer, clock) {
            self.press_launch(rate_view_sync(clock), layer, false)
        } else if takes_back {
            self.take_press_back(layer, clock, rate);
            self.toast_press(layer, false, true, Landed::default());
            Ok(())
        } else {
            let mut landed = Landed::default();
            self.press_part(layer, clock, rate, &mut landed)
                .map(|()| self.toast_press(layer, false, false, landed))
        };
        self.keep_missing_part_along(layer);
        if let Err(error) = answered {
            self.show_toast(error);
        }
    }

    /// The part whose rates the page shows.
    fn rate_view_clock(&self) -> LayerClock {
        match self.display.ui.shift_held {
            true => LayerClock::Line,
            false => LayerClock::Behavior,
        }
    }

    pub(in crate::native_runner) fn apply_play_rate_overlay(&self, leds: &mut [LedColor]) {
        self.dim_leds(leds, 4);
        let clock = self.rate_view_clock();
        let straight = match clock {
            LayerClock::Line => LedColor::WHITE,
            LayerClock::Behavior => LedColor::GREEN,
        };
        for layer in 0..GRID_HEIGHT {
            if self.layer_is_empty(layer) {
                for x in 0..GRID_WIDTH {
                    self.set_display_led(leds, x, layer, LedColor::BLACK);
                }
                continue;
            }
            let shows = clock == LayerClock::Behavior || self.layer_scans(layer);
            let playing = shows.then(|| self.playing_rate(layer, clock));
            let waiting = match self.waiting_action(layer, clock).filter(|_| shows) {
                Some(PartAction::Rate(pulses)) => Some(note_unit_from_pulses(pulses)),
                Some(PartAction::Sync) => playing,
                _ => None,
            };
            for (x, rate) in RATE_COLUMNS.iter().enumerate() {
                let color = if rate.ends_with('T') {
                    LedColor::BLUE
                } else {
                    straight
                };
                let color = if waiting == Some(*rate) {
                    self.blinking(color)
                } else if playing == Some(*rate) {
                    color
                } else {
                    color.dim(5)
                };
                self.set_display_led(leds, x, layer, color);
            }
        }
    }

    /// A `none` layer, dark on the per-layer Play pages and ignoring their presses.
    pub(in crate::native_runner) fn layer_is_empty(&self, layer: usize) -> bool {
        self.layers
            .get(layer)
            .is_none_or(|layer| layer.behavior_id == "none")
    }

    /// The rate part `clock` of layer `layer` plays at.
    fn playing_rate(&self, layer: usize, clock: LayerClock) -> &'static str {
        note_unit_from_pulses(self.step_pulses(layer, clock))
    }
}

fn rate_view_sync(clock: LayerClock) -> LaunchAction {
    match clock {
        LayerClock::Behavior => LaunchAction::SyncBehavior,
        LayerClock::Line => LaunchAction::SyncScan,
    }
}
