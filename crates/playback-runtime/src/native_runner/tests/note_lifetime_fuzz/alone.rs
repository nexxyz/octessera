//! The alone phase: layers 2 and 3 each plainly alone on a Hold Synth, whose settled tiles and
//! a fresh row must hold their pitches.

use super::super::*;
use super::changes::{clear_stamps, free_scan, full_intensity, set_x_binding};
use super::menu_edits::{menu_number, menu_pick, menu_pick_value, place_layer};
use super::setup::{KEYS_LAYERS, LOOPER};
use super::{Run, STEP, TILES};

impl Run {
    /// Layers 2 and 3 each plainly alone on a Hold Synth no other layer plays from the start, slots
    /// 2 and 4, in Scale mode with no Delay or Retrig and X Pitch on, layer 1 and the Looper sent
    /// back to their own slots if they moved there, the lit tiles let go for a step and pressed
    /// again, so the settled ones must hold their pitches.
    pub(super) fn alone_on_a_hold_synth(&mut self, at: &str, step: usize) {
        for (layer, slot) in [(1, 1), (2, 3)] {
            let runner = &mut self.runner;
            let prefix = format!("layers.{layer}.link");
            place_layer(runner, layer, slot + 1);
            menu_pick(runner, &format!("{prefix}.mapping.activate.action"), 1);
            menu_pick(runner, &format!("{prefix}.mapping.stable.action"), 0);
            clear_stamps(runner, layer);
            full_intensity(runner, layer);
            free_scan(runner, layer);
            for (field, value) in [
                ("scanMode", "none"),
                ("arp.mode", "none"),
                ("triggerProbabilityMode", "full"),
                ("pitch.mode", "scale"),
            ] {
                menu_pick_value(runner, &format!("{prefix}.{field}"), value);
            }
            menu_pick_value(runner, &format!("instruments.{slot}.type"), "synth");
            menu_pick_value(runner, &format!("instruments.{slot}.noteBehavior"), "hold");
            if runner.instrument_muted(slot as usize) {
                runner.toggle_instrument_mute(slot as usize);
            }
            for slot in 0..2 {
                set_x_binding(runner, layer, slot, None);
            }
            runner.layers[layer]
                .param_mods
                .y
                .iter_mut()
                .for_each(|binding| *binding = None);
        }
        // Layer 1 and the Looper back on their own slots if they moved onto these.
        for (layer, home) in [(0, 0), (LOOPER, 4)] {
            if [1, 3].iter().any(|slot| self.plays(layer, *slot)) {
                place_layer(&mut self.runner, layer, home + 1);
            }
        }
        // X Pitch on, so each tile of a row plays its own pitch.
        for layer in [1, 2] {
            let runner = &mut self.runner;
            menu_number(runner, &format!("layers.{layer}.link.pitch.xSteps"), 1);
        }
        let messages = self.runner.messages_without_snapshot().unwrap();
        self.hear(at, &messages);
        let lit = [1, 2].map(|layer| {
            (0..TILES)
                .filter(|index| self.lit[layer][*index])
                .collect::<Vec<_>>()
        });
        for (layer, tiles) in [1, 2].into_iter().zip(&lit) {
            for index in tiles {
                self.set_tile(at, layer, *index, false, step);
            }
        }
        // A step of each, so the drains the changes leave for their next steps land first.
        let steps = [1, 2].map(|layer| self.runner.step_pulses_for_layer(layer));
        for offset in 0..steps.into_iter().max().unwrap_or(STEP) {
            self.pulse(&format!("{at}{offset}"));
        }
        for (layer, tiles) in [1, 2].into_iter().zip(&lit) {
            for index in tiles {
                self.set_tile(at, layer, *index, true, step);
            }
        }
        self.row_alone(at, step);
    }

    /// After the last step, layer 3 alone on its Hold Synth with its Off row sent nowhere and one
    /// pitch along its rows: a tile tapped and let go has no note left, so a press of it at
    /// intensity 0 leaves the note another tile holds on that pitch.
    pub(super) fn silent_press_beside_a_held_tile(&mut self, step: usize) {
        let at = "silent";
        self.alone_on_a_hold_synth(at, step);
        let slot = self.plays_alone(2).expect("layer 3 plays alone");
        let runner = &mut self.runner;
        menu_pick_value(runner, "layers.2.link.mapping.deactivate.action", "none");
        menu_number(runner, "layers.2.link.pitch.xSteps", 0);
        // A press plays as it goes down, not at the layer's next step.
        menu_pick_value(runner, "layers.2.build.keys.quantize", "immediate");
        let [tapped, held] = [GRID_WIDTH * 7, GRID_WIDTH * 7 + 1];
        for (index, lit) in [
            (tapped, false),
            (held, false),
            (tapped, true),
            (tapped, false),
            (held, true),
        ] {
            self.set_tile(at, 2, index, lit, step);
        }
        let pitch = self.pitch_of(2, held).expect("a pitch");
        assert!(self.runner.held_keys.held(slot as u8).contains(&pitch));
        menu_number(&mut self.runner, "layers.2.link.intensity.offset", -127);
        self.set_tile(at, 2, tapped, true, step);
        let keys = self.runner.held_keys.held(slot as u8);
        assert!(
            keys.contains(&pitch),
            "{at}: tile {tapped}'s press at 0 ends tile {held}'s {pitch}, leaving {keys:?}"
        );
        self.set_tile(at, 2, tapped, false, step);
        full_intensity(&mut self.runner, 2);
    }

    /// Layers 2 and 3, alone on their Hold Synths, also light a row each that the frames leave
    /// dark, let go first on every Keys layer a full frame lit it on, and once nothing of theirs is
    /// still waiting, every one of those tiles holds its key.
    fn row_alone(&mut self, at: &str, step: usize) {
        for layer in 0..KEYS_LAYERS {
            for index in GRID_WIDTH * 6..GRID_WIDTH * 8 {
                if self.lit[layer][index] {
                    self.set_tile(at, layer, index, false, step);
                }
            }
        }
        // Their Notes In keys let up and their waiting events played out first, and every press
        // and release their steps still quantize landed, so both play alone with nothing of
        // theirs still waiting that may end a key the row shares. A tap let go before its step
        // lights its tile for that step and lets its pitch go at the next, so each waits two
        // of its own steps.
        for (channel, note) in self.runner.keyboard_keys() {
            if [1, 3].contains(&channel) {
                self.notes_in(at, channel, note, 0);
            }
        }
        let ticks = self.runner.transport.layer_ticks.clone();
        for offset in 0..32 * STEP {
            if [1, 2].iter().all(|layer| {
                let shown = self.runner.layers[*layer].engine.model().unwrap().tiles;
                let stepped =
                    self.runner.transport.layer_ticks[*layer].saturating_sub(ticks[*layer]);
                stepped >= 2
                    && self.runner.delayed_link_events[*layer].is_empty()
                    && shown[..] == self.lit[*layer][..]
            }) {
                break;
            }
            self.pulse(&format!("{at}wait{offset}"));
        }
        let mut wait = 0;
        // One row each, on tiles no Keys layer holds, as one finger holds a tile.
        let fresh = [1, 2].map(|layer| {
            let shown = self.runner.layers[layer].engine.model().unwrap().tiles;
            (GRID_WIDTH * (5 + layer)..GRID_WIDTH * (6 + layer))
                .filter(|index| {
                    (0..KEYS_LAYERS).all(|keys| !self.lit[keys][*index]) && !shown[*index]
                })
                .collect::<Vec<_>>()
        });
        for (layer, tiles) in [1, 2].into_iter().zip(&fresh) {
            for index in tiles {
                self.set_tile(at, layer, *index, true, step);
            }
            wait = wait.max(2 * self.runner.step_pulses_for_layer(layer));
        }
        for offset in 0..wait {
            self.pulse(&format!("{at}row{offset}"));
        }
        self.forget_pitches();
        for (layer, tiles) in [1, 2].into_iter().zip(fresh) {
            let Some(slot) = self.plays_alone(layer) else {
                continue;
            };
            // A stamp's Retrig hit or Delay still waiting may yet strike or end a key the row shares.
            if !self.checks
                || self.transposed_otherwise(layer, slot)
                || !self.runner.delayed_link_events[layer].is_empty()
            {
                continue;
            }
            let held = self.runner.held_keys.held(slot as u8);
            self.row_checks[layer] += tiles.len();
            for index in tiles {
                let pitch = self.pitch_of(layer, index);
                assert!(
                    pitch.is_some_and(|pitch| held.contains(&pitch)),
                    "{at}: layer {}'s lit tile {index} plays {pitch:?}, but slot {slot} holds \
                     {held:?}",
                    layer + 1
                );
            }
        }
    }
}
