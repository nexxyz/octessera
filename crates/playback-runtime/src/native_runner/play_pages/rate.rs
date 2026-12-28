use super::super::led_color::LedColor;
use super::super::{NativeRunner, GRID_HEIGHT, GRID_WIDTH};
use crate::timing_units::{note_unit_from_pulses, note_unit_to_pulses};

const RATE_COLUMNS: [&str; GRID_WIDTH] =
    ["1/32", "1/16T", "1/16", "1/8T", "1/8", "1/4T", "1/4", "1/2"];

impl NativeRunner {
    /// The plain view sets Build Step Rate, the Shift view Link Scan Unit, both at the layer's
    /// Change At. The lit tile is a Sync Layer at that moment. While a rate waits, its tile or the
    /// lit one takes it back, as a second press of the lit tile does its Sync, and a new rate takes
    /// the Sync's place.
    pub(in crate::native_runner) fn handle_play_rate_press(&mut self, x: usize, y: usize) {
        let layer = y.min(GRID_HEIGHT - 1);
        if self.layer_is_empty(layer) {
            return;
        }
        let scan_view = self.display.ui.shift_held;
        if scan_view && !self.layer_is_scanning(layer) {
            self.show_toast(format!("L{}: not scanning", layer + 1));
            return;
        }
        let pressed = RATE_COLUMNS[x.min(GRID_WIDTH - 1)];
        let playing = self.playing_rate(layer, scan_view);
        let waiting = self.waiting_rate(layer, scan_view);
        if pressed == playing && waiting.is_none() {
            self.press_rate_sync(layer);
            return;
        }
        let takes_back = waiting.is_some_and(|waiting| [waiting, playing].contains(&pressed));
        let rate = if takes_back { playing } else { pressed };
        let (key, label) = if scan_view {
            (format!("layers.{layer}.link.scanUnit"), "scan")
        } else if layer == self.active_layer_index {
            ("algorithmStep".to_string(), "rate")
        } else {
            (format!("layers.{layer}.algorithmStep"), "rate")
        };
        if self.menu.value_for_key(&key).is_none() {
            return;
        }
        self.play_live.launch[layer].waiting.rate_sync = false;
        self.menu.set_enum_value_for_key(&key, rate);
        if !self.dispatch_play_menu_key(&key) {
            return;
        }
        if takes_back || self.waiting_rate(layer, scan_view).is_some() {
            let at = self.layers[layer].change_at_as_set();
            self.toast_waiting(layer, false, takes_back, Some(at));
        } else {
            self.show_toast(format!("L{} {label} {rate}", layer + 1));
        }
    }

    fn press_rate_sync(&mut self, layer: usize) {
        let in_time = self.layer_is_in_time(layer);
        let waiting = &mut self.play_live.launch[layer].waiting;
        let takes_back = std::mem::take(&mut waiting.rate_sync);
        waiting.rate_sync = !takes_back && !in_time;
        if in_time && !takes_back {
            self.count_from_the_song(layer);
        }
        let waiting = self.play_live.launch[layer].waiting;
        let at = waiting
            .rate_sync
            .then(|| self.layers[layer].change_at_as_set());
        self.toast_waiting(layer, false, takes_back, at);
    }

    /// Whether a tile of layer `layer`'s grid row waits, on either view.
    pub(super) fn rate_tile_waits(&self, layer: usize) -> bool {
        self.play_live.launch[layer].waiting.rate_sync
            || self.waiting_rate(layer, false).is_some()
            || self.waiting_rate(layer, true).is_some()
    }

    pub(in crate::native_runner) fn apply_play_rate_overlay(&self, leds: &mut [LedColor]) {
        self.dim_leds(leds, 4);
        let scan_view = self.display.ui.shift_held;
        let straight = if scan_view {
            LedColor::WHITE
        } else {
            LedColor::GREEN
        };
        for layer in 0..GRID_HEIGHT {
            if self.layer_is_empty(layer) {
                for x in 0..GRID_WIDTH {
                    self.set_display_led(leds, x, layer, LedColor::BLACK);
                }
                continue;
            }
            let shows = !scan_view || self.layer_is_scanning(layer);
            let playing = shows.then(|| self.playing_rate(layer, scan_view));
            let waiting = self.waiting_rate(layer, scan_view);
            let syncs = self.play_live.launch[layer].waiting.rate_sync;
            for (x, rate) in RATE_COLUMNS.iter().enumerate() {
                let color = if rate.ends_with('T') {
                    LedColor::BLUE
                } else {
                    straight
                };
                let color = if waiting == Some(*rate) || syncs && playing == Some(*rate) {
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

    /// The Step Rate, or on the Shift view the Scan Unit, layer `layer` plays with.
    fn playing_rate(&self, layer: usize, scan_view: bool) -> &'static str {
        let pulses = if scan_view {
            note_unit_to_pulses(&self.layers[layer].link.scan_unit)
        } else {
            self.layer_step_rate_pulses(layer)
        };
        note_unit_from_pulses(pulses)
    }

    /// The one it goes to at its Change At, if another one plays until then.
    fn waiting_rate(&self, layer: usize, scan_view: bool) -> Option<&'static str> {
        let pulses = if scan_view {
            note_unit_to_pulses(&self.layers[layer].link_as_set().scan_unit)
        } else {
            self.step_rate_as_set(layer)
        };
        let set = note_unit_from_pulses(pulses);
        (set != self.playing_rate(layer, scan_view)).then_some(set)
    }
}
