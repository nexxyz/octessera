//! Random presses of the Launch page's actions and Scan Dir tiles, on one layer or on all, at every
//! Launch At, over whatever the script left sounding: layers pause, freeze, launch and sync
//! while others play on. At the end every layer plays again, in time with the song.

use super::super::*;
use super::menu_edits::menu_pick_value;
use super::setup::KEYS_LAYERS;
use super::{Run, TILES};
use crate::native_runner::launch::{LaunchAction, LAUNCH_AT_KEY};

const PRESSES: usize = 10;

impl Run {
    pub(super) fn launch_page(&mut self, at: &str, step: usize) {
        self.ensure_playing(at);
        for press in 0..PRESSES {
            let at = format!("{at}press{press}");
            let launch_at = ChangeAt::ALL[self.rng.below(3) as usize];
            menu_pick_value(&mut self.runner, LAUNCH_AT_KEY, launch_at.wire_name());
            let layer = self.rng.below(LAYER_COUNT as u64) as usize;
            let all = self.rng.chance(20);
            if self.rng.chance(20) {
                self.press_scan_dir(layer);
            } else {
                let action = LaunchAction::ALL[self.rng.below(5) as usize];
                self.press_launch_action(&at, action, layer, all);
            }
            for offset in 0..self.rng.below(40) {
                self.pulse(&format!("{at}+{offset}"));
            }
            self.move_a_finger(&at, step);
        }
        self.check_keys(at, true);
        menu_pick_value(&mut self.runner, LAUNCH_AT_KEY, "beat");
        let at = format!("{at}back");
        for layer in 0..LAYER_COUNT {
            let state = self.runner.play_live.launch[layer];
            if state.waiting.pause.unwrap_or(state.paused) {
                self.press_launch_action(&at, LaunchAction::Pause, layer, false);
            }
            if state.waiting.freeze.unwrap_or(state.frozen) {
                self.press_launch_action(&at, LaunchAction::Freeze, layer, false);
            }
            if !state.waiting.sync {
                self.press_launch_action(&at, LaunchAction::Sync, layer, false);
            }
        }
        for offset in 0..2 * crate::timing_units::BEAT_PULSES {
            self.pulse(&format!("{at}+{offset}"));
        }
        for (layer, state) in self.runner.play_live.launch.iter().enumerate() {
            assert!(
                !state.paused && !state.frozen && state.waiting == Default::default(),
                "{at}: layer {layer} is still {state:?}"
            );
        }
        self.unsettle(true);
    }

    /// Lets go of a tile held on a Keys layer, or presses another one there, so quantized presses
    /// and releases land on layers that pause, freeze and start over.
    fn move_a_finger(&mut self, at: &str, step: usize) {
        let layer = self.rng.below(KEYS_LAYERS as u64) as usize;
        let held = (0..TILES).filter(|index| self.lit[layer][*index]);
        let held = held.collect::<Vec<_>>();
        if held.is_empty() || self.rng.chance(40) {
            let index = self.rng.below(TILES as u64) as usize;
            if !self.lit[layer][index] {
                self.set_tile(at, layer, index, true, step);
            }
        } else {
            let index = held[self.rng.below(held.len() as u64) as usize];
            self.set_tile(at, layer, index, false, step);
        }
    }

    fn press_launch_action(&mut self, at: &str, action: LaunchAction, layer: usize, all: bool) {
        if !self.runner.launch_applies(action, layer) {
            return;
        }
        self.runner.press_launch(action, layer, all).unwrap();
        let messages = self.runner.messages_without_snapshot().unwrap();
        self.hear(at, &messages);
        self.unsettle(true);
    }

    fn press_scan_dir(&mut self, layer: usize) {
        if self.runner.layer_is_scanning(layer) {
            let column = 5 + self.rng.below(3) as usize;
            self.runner.catch_up_menu();
            self.runner.handle_play_launch_press(column, layer);
        }
    }
}
