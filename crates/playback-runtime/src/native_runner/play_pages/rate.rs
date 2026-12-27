use super::super::led_color::LedColor;
use super::super::{NativeRunner, GRID_HEIGHT, GRID_WIDTH};

const RATE_COLUMNS: [&str; GRID_WIDTH] =
    ["1/32", "1/16T", "1/16", "1/8T", "1/8", "1/4T", "1/4", "1/2"];

impl NativeRunner {
    /// The plain view sets Build Step Rate, the Shift view Link Scan Unit; pressing the lit tile
    /// resyncs the layer instead.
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
        let rate = RATE_COLUMNS[x.min(GRID_WIDTH - 1)];
        if rate == self.play_rate_current_unit(layer, scan_view) {
            self.play_live.rate_resyncs[layer] = true;
            self.show_toast(format!("L{} resync", layer + 1));
            return;
        }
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
        self.menu.set_enum_value_for_key(&key, rate);
        if !self.dispatch_play_menu_key(&key) {
            return;
        }
        self.show_toast(format!("L{} {label} {rate}", layer + 1));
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
            let current = (!scan_view || self.layer_is_scanning(layer))
                .then(|| self.play_rate_current_unit(layer, scan_view));
            for (x, rate) in RATE_COLUMNS.iter().enumerate() {
                let color = if rate.ends_with('T') {
                    LedColor::BLUE
                } else {
                    straight
                };
                let color = if current == Some(*rate) {
                    color
                } else {
                    color.dim(5)
                };
                self.set_display_led(leds, x, layer, color);
            }
        }
    }

    /// Starts layer `layer`, which the Rate page asked to resync, over on `bar`, as at Play: its
    /// first step and scan, a Looper's position, a Sequencer's count and page, a pattern's cycle.
    pub(in crate::native_runner) fn resync_layer(&mut self, layer: usize, bar: u64) {
        self.start_layer_steps(layer, bar);
        let engine = &mut self.layers[layer].engine;
        engine.set_interpretation_tick(0);
        if engine.behavior().restarts_on_resync() {
            engine.restart_transport_phase();
        }
        self.sync_page_rows(layer);
    }

    /// A `none` layer, dark on the per-layer Play pages and ignoring their presses.
    pub(in crate::native_runner) fn layer_is_empty(&self, layer: usize) -> bool {
        self.layers
            .get(layer)
            .is_none_or(|layer| layer.behavior_id == "none")
    }

    fn layer_is_scanning(&self, layer: usize) -> bool {
        self.layers
            .get(layer)
            .map(|layer| layer.link_as_set())
            .is_some_and(|link| link.scan_mode == super::super::ScanMode::Scanning)
    }

    fn play_rate_current_unit(&self, layer: usize, scan_view: bool) -> &'static str {
        let pulses = if scan_view {
            self.layers
                .get(layer)
                .map(|layer| layer.link_as_set())
                .map_or(0, |link| {
                    crate::timing_units::note_unit_to_pulses(&link.scan_unit)
                })
        } else {
            self.step_rate_as_set(layer)
        };
        crate::timing_units::note_unit_from_pulses(pulses)
    }
}
