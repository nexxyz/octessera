//! The fuzz's random transport, Notes In and patch-load events.

use super::super::*;
use super::changes::CHANGED;
use super::setup::{pinned, KEYS_LAYERS, LOOPER, PLAIN, PLAIN_SLOT};
use super::Run;
use platform_core::DeviceInput;

/// What a patch load puts in place of the running patch.
#[derive(Clone, Copy, PartialEq)]
enum Load {
    /// The running patch, sometimes at another tempo, through the patch store.
    Stored,
    /// The running patch straight into the runtime, as a preset load does.
    Preset,
    /// Another patch through the store: two layers trade their rows and stamps, and one turns its
    /// scan on or off.
    Other,
}

impl Run {
    /// Stop, Pause, Panic, a MIDI Start or Continue while playing, a resync, a Notes In key,
    /// chord or echo, a Looper punch or a patch load. Anything that drains first checks the held
    /// keys.
    pub(super) fn transport_or_midi(&mut self, step: usize) {
        let at = format!("{step}!");
        self.check_keys(&at, true);
        match self.rng.below(17) {
            0 => self.stop(&at, step, false),
            1 => self.pause(&at),
            2 => self.panic(&at),
            3 | 4 => self.notes_in_key(&at),
            5 | 11..=13 => {
                let slot = if self.rng.chance(50) {
                    PLAIN_SLOT as u8
                } else {
                    self.rng.below(INSTRUMENT_COUNT as u64) as u8
                };
                self.echo(&at, slot);
            }
            6 => {
                let punch = platform_core::BehaviorActionInput {
                    action_type: "toggleMode".into(),
                };
                self.press(&at, LOOPER, DeviceInput::BehaviorAction(punch));
            }
            7 => self.patch_load(&at, Load::Stored),
            8 => self.patch_load(&at, Load::Preset),
            9 => self.patch_load(&at, Load::Other),
            10 => self.chord(&at),
            14 => self.midi_start_or_continue(&at, true),
            15 => self.midi_start_or_continue(&at, false),
            16 => self.resync(&at, false, None),
            _ => {}
        }
    }

    /// Loads another patch: two layers trade their rows and stamps, and one turns its scan on or
    /// off.
    pub(super) fn load_other_patch(&mut self, at: &str) {
        self.patch_load(at, Load::Other);
    }

    /// Loads a patch as `load` says; either way the load drains every key, so none stays held.
    /// The fingers on the real grid input let go first, and the load lets go of the keyboard's.
    fn patch_load(&mut self, at: &str, load: Load) {
        let fingers = self.fingers.clone();
        for (index, layer) in fingers {
            self.set_tile(at, layer, index, false, self.step);
        }
        if load == Load::Other {
            self.counts.other_loads += 1;
        }
        self.bend_a_row(at);
        let mut payload = self.runner.config_payload();
        if self.rng.chance(30) {
            payload["runtimeConfig"]["transport"]["bpm"] = json!(60 + self.rng.below(120));
        }
        let mut patch = split_system_patch_documents(&payload).unwrap().patch;
        if load == Load::Other {
            // The poly layers keep their rows, so their lanes keep one pitch each.
            let layers = CHANGED
                .into_iter()
                .filter(|layer| !pinned(self.seed, *layer))
                .collect::<Vec<_>>();
            let first = layers[self.rng.below(layers.len() as u64) as usize];
            let second = layers[self.rng.below(layers.len() as u64) as usize];
            let links = &mut patch["runtimeConfig"]["layers"];
            for key in ["mapping", "delayStamps", "delayStampTiles"] {
                let rows = links[first]["link"][key].take();
                links[first]["link"][key] = links[second]["link"][key].take();
                links[second]["link"][key] = rows;
            }
            let scan = &mut links[first]["link"]["scanMode"];
            *scan = json!(if *scan == json!("scanning") {
                "none"
            } else {
                "scanning"
            });
        }
        if load == Load::Preset {
            self.runner
                .apply_patch_payload_preserving_device(patch)
                .unwrap();
        } else {
            let result = RuntimeStoreResult::LoadDefaultResult {
                payload: Some(patch),
            };
            self.runner.catch_up_menu();
            self.runner.apply_store_result(result).unwrap();
        }
        self.unsettle(true);
        assert_eq!(
            self.runner.tile_holders,
            Default::default(),
            "{at}: a patch load starts with empty hands"
        );
        self.keyboard.clear();
        self.pedals = [false; LAYER_COUNT];
        self.runner.transpose.enabled[PLAIN] = false;
        let held = self.runner.held_keys.held_count();
        assert_eq!(held, 0, "{at}: a patch load leaves {held} keys held");
        let messages = self.runner.messages_without_snapshot().unwrap();
        self.hear(at, &messages);
        self.sinks.bends.assert_at_rest(at);
        for layer in 0..KEYS_LAYERS {
            let tiles = self.runner.layers[layer].engine.model().unwrap().tiles;
            self.lit[layer].copy_from_slice(&tiles);
            for tile in (0..tiles.len()).filter(|tile| tiles[*tile]) {
                self.runner.tile_holders.finger_down(layer, tile);
            }
        }
        if self.runner.transport.transport != RuntimeTransportState::Playing {
            self.input(at, json!({ "type": "button_s", "pressed": true }));
        }
    }
}
