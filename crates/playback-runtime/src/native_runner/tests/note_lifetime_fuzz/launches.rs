//! Random presses of every tile of the Launch page, with Shift and with All held, playing, paused and
//! over a Stop, over whatever the script left sounding: layers and their parts pause, restart, sync
//! and turn round while others play on. At the end every layer plays again, in time with the song.

use super::super::*;
use super::changes::CHANGED;
use super::menu_edits::menu_pick_value;
use super::setup::KEYS_LAYERS;
use super::{Run, TILES};
use crate::native_runner::algorithm::LayerClock;
use crate::native_runner::launch::{LaunchAction, LAUNCH_AT_KEY};

const PRESSES: usize = 10;

impl Run {
    pub(super) fn launch_page(&mut self, at: &str, step: usize) {
        self.ensure_playing(at);
        for press in 0..PRESSES {
            let at = format!("{at}press{press}");
            let pauses = self.rng.chance(20);
            if pauses {
                self.play_button(&at);
            }
            self.press_a_launch_tile(&at);
            if pauses {
                self.play_button(&at);
            }
            for offset in 0..self.rng.below(40) {
                self.pulse(&format!("{at}+{offset}"));
            }
            self.move_a_finger(&at, step);
        }
        self.check_keys(at, true);
        if self.rng.chance(30) {
            self.stop(&format!("{at}stop"), step, false);
        }
        menu_pick_value(&mut self.runner, LAUNCH_AT_KEY, "beat");
        let at = format!("{at}back");
        let sync = LaunchAction::SyncLayer;
        for layer in 0..LAYER_COUNT {
            let applies = self.runner.launch_applies(sync, layer);
            if applies && !self.runner.launch_waits(sync, layer) {
                self.runner.press_launch(sync, layer, false).unwrap();
            }
        }
        self.hear_launch(&at);
        for offset in 0..crate::timing_units::BAR_PULSES {
            self.pulse(&format!("{at}+{offset}"));
        }
        for layer in (0..LAYER_COUNT).filter(|layer| self.runner.launch_applies(sync, *layer)) {
            let clocks = self.runner.transport.layer_clocks[layer];
            assert_eq!(
                LayerClock::ALL.map(|clock| clocks.count(clock).paused),
                [false; 2],
                "{at}: layer {layer} is still paused"
            );
            assert_eq!(
                self.runner.play_live.waiting_presses[layer], [None; 2],
                "{at}"
            );
            assert!(!self.runner.launch_is_out_of_time(sync, layer), "{at}");
        }
    }

    fn play_button(&mut self, at: &str) {
        self.input(at, json!({ "type": "button_s", "pressed": true }));
        self.unsettle(true);
    }

    fn hear_launch(&mut self, at: &str) {
        let messages = self.runner.messages_without_snapshot().unwrap();
        self.hear(at, &messages);
        self.unsettle(true);
    }

    /// The Launch page's restart or Restart Layer while playing, at once, on a random changed layer under a tile
    /// and a Notes In key pressed there just before: every key a live key down holds rings on,
    /// nothing the layer's steps started is held any more, but where a scan line plays on over a
    /// Restart Layer, and the key's key-up lets go of it.
    pub(super) fn start_over_under_keys(&mut self, at: &str, step: usize) {
        self.ensure_playing(at);
        for (round, on_page) in [true, false].into_iter().enumerate() {
            let at = format!("{at}u{round}");
            let layer = CHANGED[self.rng.below(CHANGED.len() as u64) as usize];
            if self.runner.layers[layer].behavior_id == "none" {
                continue;
            }
            self.move_a_finger(&at, step);
            let note = 48 + self.rng.below(24) as u8;
            self.notes_in(&at, layer as u8, note, 100);
            let rings = self.ringing_keys();
            if on_page {
                let restart = LaunchAction::RestartLayer;
                self.runner.press_launch(restart, layer, false).unwrap();
                self.runner.land_all_before_rewind().unwrap();
            } else {
                self.runner.restart_layer(layer).unwrap();
            }
            let messages = self.runner.messages_without_snapshot().unwrap();
            self.hear(&at, &messages);
            self.unsettle(true);
            let held = self.holding_keys();
            let cut = rings.iter().filter(|key| !held.contains(key));
            let cut = cut.collect::<Vec<_>>();
            assert!(cut.is_empty(), "{at}: {cut:?} cut, which live keys hold");
            let line_plays_on = !on_page && self.runner.layer_scans(layer);
            for slot in 0..INSTRUMENT_COUNT as u8 {
                for (pitch, sound, _, origin, _, live) in self.runner.held_keys.keys_of(slot) {
                    let held_live = self.runner.live_keys.iter().any(|key| {
                        self.runner.layers[key.layer].link.arp.mode == ArpMode::None
                            && key.holds(&self.runner.instruments, (slot, pitch, sound.pad_voice()))
                    });
                    assert!(
                        line_plays_on || origin.0 != Some(layer) || live || held_live,
                        "{at}: slot {slot} still holds pitch {pitch} as {sound:?} of L{}'s steps",
                        layer + 1
                    );
                }
            }
            self.notes_in(&at, layer as u8, note, 0);
            self.check_keys(&at, true);
        }
    }

    /// Lets go of a tile held on a Keys layer, or presses another one there, so quantized presses
    /// and releases land on layers that pause and start over.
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

    /// Presses any tile of the page, the ones that do nothing among them.
    fn press_a_launch_tile(&mut self, at: &str) {
        let (x, y) = (self.rng.below(8) as usize, self.rng.below(8) as usize);
        self.runner.catch_up_menu();
        self.runner.display.ui.shift_held = self.rng.chance(40);
        self.runner.play_live.launch_all = self.rng.chance(20);
        self.runner.handle_play_launch_press(x, y);
        self.runner.display.ui.shift_held = false;
        self.runner.play_live.launch_all = false;
        self.hear_launch(at);
    }
}
