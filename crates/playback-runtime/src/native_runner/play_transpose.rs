use super::led_color::LedColor;
use super::{InstrumentType, NativeRunner, TriggerAction, GRID_HEIGHT, GRID_WIDTH, LAYER_COUNT};

pub(super) fn play_transpose_offset_at(x: usize, y: usize) -> Option<i8> {
    if x == 0 || y == 0 || y == 7 || x >= GRID_WIDTH || y >= GRID_HEIGHT {
        return None;
    }
    let octave = match y {
        1 | 2 => -1,
        3 | 4 => 0,
        5 | 6 => 1,
        _ => return None,
    };
    let semitone = match y {
        1 | 3 | 5 => [0, 2, 4, 5, 7, 9, 11].get(x - 1).copied(),
        2 | 4 | 6 => match x {
            1 => Some(1),
            2 => Some(3),
            4 => Some(6),
            5 => Some(8),
            6 => Some(10),
            _ => None,
        },
        _ => None,
    }?;
    Some((semitone + octave * 12) as i8)
}

/// The Transpose page's live state per layer, never saved: on or off, and the offset.
#[derive(Clone, Debug)]
pub(super) struct PlayTranspose {
    pub(super) enabled: Vec<bool>,
    pub(super) offsets: Vec<i8>,
}

impl Default for PlayTranspose {
    fn default() -> Self {
        Self {
            enabled: vec![true; LAYER_COUNT],
            offsets: vec![0; LAYER_COUNT],
        }
    }
}

impl NativeRunner {
    pub(super) fn handle_play_transpose_grid_press(&mut self, x: usize, y: usize) {
        if x == 0 {
            self.toggle_play_transpose_layer(y);
            self.queue_slot_bends();
            return;
        }
        if y == GRID_HEIGHT - 1 {
            if x < GRID_WIDTH {
                self.press_bend_strip(x, std::time::Instant::now());
            }
            return;
        }
        let Some(offset) = play_transpose_offset_at(x, y) else {
            return;
        };
        let mut changed = 0;
        for layer in 0..self.transpose.offsets.len() {
            if self.transpose.enabled.get(layer) == Some(&true)
                && self.play_transpose_layer_eligible(layer)
                && self.transpose.offsets[layer] != offset
            {
                self.transpose.offsets[layer] = offset;
                changed += 1;
            }
        }
        if changed > 0 {
            self.show_toast(format!("Transpose {offset:+}"));
        }
    }

    pub(super) fn toggle_all_play_transpose_layers(&mut self) {
        let any_off = (0..self.transpose.enabled.len()).any(|layer| {
            self.play_transpose_layer_eligible(layer)
                && self.transpose.enabled.get(layer) != Some(&true)
        });
        for layer in 0..self.transpose.enabled.len() {
            if self.play_transpose_layer_eligible(layer) {
                self.transpose.enabled[layer] = any_off;
            }
        }
        self.queue_slot_bends();
        self.show_toast(if any_off {
            "Transpose all on"
        } else {
            "Transpose all off"
        });
    }

    /// The semitones Play Transpose shifts a layer's notes by; 0 when it does not apply.
    pub(super) fn play_transpose_offset_for_layer(&self, layer: usize) -> i8 {
        match self.transpose.offsets.get(layer) {
            Some(&offset)
                if self.transpose.enabled.get(layer) == Some(&true)
                    && self.play_transpose_layer_eligible(layer) =>
            {
                offset
            }
            _ => 0,
        }
    }

    pub(super) fn apply_play_transpose_overlay(&self, leds: &mut [LedColor]) {
        self.dim_leds(leds, 4);
        for layer in 0..GRID_HEIGHT {
            let eligible = self.play_transpose_layer_eligible(layer);
            let enabled = self.transpose.enabled.get(layer) == Some(&true);
            let color = if eligible && enabled {
                LedColor::GREEN
            } else if eligible {
                LedColor::SYSTEM.dim(4)
            } else {
                LedColor::BLACK
            };
            self.set_display_led(leds, 0, layer, color);
        }
        let selected_offsets = (0..self.transpose.offsets.len())
            .filter(|layer| {
                self.transpose.enabled.get(*layer) == Some(&true)
                    && self.play_transpose_layer_eligible(*layer)
            })
            .map(|layer| self.transpose.offsets[layer])
            .collect::<Vec<_>>();
        for x in 1..GRID_WIDTH {
            let held = self.bend_strip_held() == Some(x);
            let color = if held {
                LedColor::GREEN
            } else if x == 4 {
                LedColor::WHITE
            } else {
                LedColor::BLUE.dim(3)
            };
            self.set_display_led(leds, x, GRID_HEIGHT - 1, color);
        }
        for y in 1..=6 {
            for x in 1..GRID_WIDTH {
                if let Some(offset) = play_transpose_offset_at(x, y) {
                    let selected = selected_offsets.contains(&offset);
                    let color = if selected {
                        LedColor::GREEN
                    } else if offset == 0 {
                        LedColor::WHITE
                    } else {
                        LedColor::BLUE.dim(3)
                    };
                    self.set_display_led(leds, x, y, color);
                }
            }
        }
    }

    /// Whether Play Transpose is on for `layer` and it plays something Transpose reaches.
    pub(super) fn play_transpose_layer_on(&self, layer: usize) -> bool {
        self.transpose.enabled.get(layer) == Some(&true)
            && self.play_transpose_layer_eligible(layer)
    }

    fn toggle_play_transpose_layer(&mut self, layer: usize) {
        if layer >= self.transpose.enabled.len() || !self.play_transpose_layer_eligible(layer) {
            return;
        }
        self.transpose.enabled[layer] = !self.transpose.enabled[layer];
    }

    fn play_transpose_layer_eligible(&self, layer: usize) -> bool {
        let Some(sense) = self.layers.get(layer).map(|layer| &layer.link) else {
            return false;
        };
        [
            (sense.activate.slot, sense.activate.action),
            (sense.stable.slot, sense.stable.action),
            (sense.deactivate.slot, sense.deactivate.action),
            (sense.live_slot, TriggerAction::NoteOn),
        ]
        .into_iter()
        .any(|(slot, action)| self.play_transpose_target_eligible(slot, action))
    }

    pub(super) fn play_transpose_target_eligible(
        &self,
        slot: usize,
        action: TriggerAction,
    ) -> bool {
        if action == TriggerAction::None {
            return false;
        }
        let Some(instrument) = self.instruments.get(slot) else {
            return false;
        };
        match instrument.kind {
            InstrumentType::Synth | InstrumentType::Fm | InstrumentType::Pluck => true,
            InstrumentType::Midi => instrument.midi_enabled,
            InstrumentType::Sampler => instrument.sample_follow_transpose,
            InstrumentType::Drum => instrument
                .drum_config
                .get("followTranspose")
                .and_then(serde_json::Value::as_bool)
                .unwrap_or(false),
            InstrumentType::None | InstrumentType::MidiDrum => false,
        }
    }
}
