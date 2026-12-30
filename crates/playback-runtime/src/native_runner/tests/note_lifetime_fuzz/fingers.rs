//! The fuzz's fingers on the real grid input, and the one Fn layer switch per seed that lets them
//! all up at once.

use super::super::*;
use super::setup::KEYS_LAYERS;
use super::{sinks, Run, TILES};
use platform_core::DeviceInput;

impl Run {
    /// A finger on tile `index` through the real grid input, with `layer` selected as a player
    /// selects it and the run's own selection back after. Once per seed, before a finger-up,
    /// another Keys layer is picked through Fn and its layer tile: the switch lets every finger's
    /// tile up at once on the layer that took it, the script's other fingers' included, so this
    /// finger-up and theirs after it end nothing.
    pub(super) fn finger(&mut self, at: &str, layer: usize, index: usize, down: bool) {
        let switch = (!down && !self.switched)
            .then(|| {
                (1..KEYS_LAYERS)
                    .map(|step| (layer + step) % KEYS_LAYERS)
                    .find(|other| {
                        !self
                            .fingers
                            .contains_key(&(display_layer_index_from_y(*other) * GRID_WIDTH))
                    })
            })
            .flatten();
        self.runner.held_keys.trace.struck.clear();
        let drains = self.runner.test_layer_drains.len();
        let shared = sinks::holders(&self.runner);
        self.runner.catch_up_menu();
        self.runner.select_active_layer(layer).unwrap();
        let mut inputs = Vec::new();
        if let Some(other) = switch {
            self.switched = true;
            let y = display_layer_index_from_y(other);
            inputs.extend([
                json!({ "type": "button_fn", "pressed": true }),
                json!({ "type": "grid_press", "x": 0, "y": y }),
                json!({ "type": "grid_release", "x": 0, "y": y }),
                json!({ "type": "button_fn", "pressed": false }),
            ]);
        }
        let kind = if down { "grid_press" } else { "grid_release" };
        let (x, y) = (index % GRID_WIDTH, index / GRID_WIDTH);
        inputs.push(json!({ "type": kind, "x": x, "y": y }));
        let messages = inputs
            .into_iter()
            .flat_map(|input| device_input(&mut self.runner, input))
            .collect::<Vec<_>>();
        if let Some(other) = switch {
            assert_eq!(
                self.runner.active_layer_index, other,
                "{at}: Fn layer select"
            );
        }
        self.runner.select_active_layer(self.selected).unwrap();
        self.watch_births(drains, shared);
        self.hear(at, &messages);
        if down {
            self.fingers.insert(index, layer);
        } else {
            self.fingers.remove(&index);
        }
        if switch.is_some() {
            let at = format!("{at}^");
            for (index, layer) in self.fingers.clone() {
                if !self.lit[layer][index] {
                    self.finger(&at, layer, index, false);
                }
            }
            for layer in 0..KEYS_LAYERS {
                for index in (0..TILES)
                    .filter(|index| self.lit[layer][*index])
                    .collect::<Vec<_>>()
                {
                    self.set_tile(&at, layer, index, false, self.step);
                }
            }
            self.let_go_of_looper(&at);
        }
    }

    /// Every finger on Keys `layer` lets go, whose behavior was picked again and starts dark.
    pub(super) fn lift_from(&mut self, at: &str, layer: usize) {
        let lit = std::mem::replace(&mut self.lit[layer], [false; TILES]);
        self.lift_fingers(at);
        for index in (0..TILES).filter(|index| lit[*index]) {
            let (x, y) = (index % GRID_WIDTH, index / GRID_WIDTH);
            self.press(at, layer, DeviceInput::GridRelease { x, y });
        }
    }

    /// Lets go, through the real grid input, of every finger on a tile the script already counts
    /// dark, as after a behavior pick.
    pub(super) fn lift_fingers(&mut self, at: &str) {
        let dark = self
            .fingers
            .iter()
            .filter(|(index, layer)| !self.lit[**layer][**index])
            .map(|(index, layer)| (*index, *layer))
            .collect::<Vec<_>>();
        for (index, layer) in dark {
            self.finger(at, layer, index, false);
        }
    }
}
