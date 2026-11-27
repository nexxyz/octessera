//! The fuzz's transport, Notes In and patch-load events.

use super::super::*;
use super::setup::{KEYS_LAYERS, LOOPER, PLAIN, PLAIN_SLOT};
use super::Run;
use platform_core::DeviceInput;

/// What a patch load puts in place of the running patch.
#[derive(Clone, Copy, PartialEq)]
enum Load {
    /// The running patch, sometimes at another tempo, through the patch store.
    Stored,
    /// The running patch straight into the runtime, as a preset load does.
    Preset,
    /// Another patch through the store: two layers trade their rows and one turns its scan on or
    /// off.
    Other,
}

impl Run {
    /// Stop, Pause, Panic, a One-Shot press while stopped, a Notes In key, chord or echo, a
    /// Looper punch or a patch load. Anything that drains first checks the bound.
    pub(super) fn transport_or_midi(&mut self, step: usize) {
        let at = format!("{step}!");
        match self.rng.below(14) {
            0 => {
                self.check_bound(&at);
                let messages = self.runner.send(HostMessage::TransportStop).unwrap();
                self.hear(&at, &messages);
                self.armed = [None; GRID_WIDTH * GRID_HEIGHT];
                let x = self.rng.below(8) as usize;
                self.press(&at, 0, DeviceInput::GridPress { x, y: 0 });
                self.lit[0][x] = true;
                self.clock += std::time::Duration::from_millis(400);
                self.runner.test_set_display_time(self.clock);
                self.input(&at, json!({ "type": "button_s", "pressed": true }));
            }
            1 => {
                self.check_bound(&at);
                self.input(&at, json!({ "type": "button_s", "pressed": true }));
                self.armed = [None; GRID_WIDTH * GRID_HEIGHT];
                self.input(&at, json!({ "type": "button_s", "pressed": true }));
            }
            2 => {
                self.check_bound(&at);
                self.runner
                    .execute_platform_action(crate::native_menu::PlatformAction::MidiPanic)
                    .unwrap();
                self.keyboard.clear();
                self.armed = [None; GRID_WIDTH * GRID_HEIGHT];
                let messages = self.runner.messages_without_snapshot().unwrap();
                self.hear(&at, &messages);
            }
            // Half the keys go up, half come down.
            3 | 4 => {
                if !self.keyboard.is_empty() && self.rng.chance(50) {
                    let index = self.rng.below(self.keyboard.len() as u64) as usize;
                    let (channel, note) = self.keyboard.swap_remove(index);
                    self.midi_note(&at, channel, note, 0);
                } else {
                    let key = (self.rng.below(6) as u8, 48 + self.rng.below(24) as u8);
                    if !self.keyboard.contains(&key) {
                        self.keyboard.push(key);
                        self.midi_note(&at, key.0, key.1, 100);
                    }
                }
            }
            // The echo of a note-off this runtime sent: a key-up of a key a layer holds but no
            // keyboard key pressed, which releases nothing; half of them reach the plain layer,
            // whose every lit tile must keep its key.
            5 | 11..=13 => {
                let slot = if self.rng.chance(50) {
                    PLAIN_SLOT as u8
                } else {
                    self.rng.below(INSTRUMENT_COUNT as u64) as u8
                };
                let held = self.runner.held_keys.held(slot);
                if !held.is_empty() {
                    let pitch = held[self.rng.below(held.len() as u64) as usize];
                    if !self.keyboard.contains(&(slot, pitch)) {
                        self.midi_note(&at, slot, pitch, 0);
                    }
                }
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
            _ => {}
        }
    }

    /// More keys than a slot's table holds, down at once on one channel: on a Hold Synth the
    /// table makes room by letting go of its oldest keys, so it ends up full with the newest
    /// among them. Not always the 64 newest: an old key transposed onto a chord key's voice takes
    /// that key with it when it goes, as two keys that share a voice end together.
    fn chord(&mut self, at: &str) {
        let channel = self.rng.below(6) as u8;
        for note in 30..100 {
            if !self.keyboard.contains(&(channel, note)) {
                self.keyboard.push((channel, note));
            }
            self.midi_note(at, channel, note, 100);
        }
        let instrument = &self.runner.instruments[usize::from(channel)];
        if instrument.kind == InstrumentType::Synth
            && instrument.note_behavior == NoteBehavior::Hold
        {
            let held = self.runner.held_keys.held(channel);
            assert!(
                held.len() == 64 && held.contains(&99),
                "{at}: a 70-key chord leaves {held:?} held"
            );
        }
    }

    /// Loads a patch as `load` says; either way the load drains every key, so none stays held.
    fn patch_load(&mut self, at: &str, load: Load) {
        self.check_bound(at);
        let mut payload = self.runner.config_payload();
        if self.rng.chance(30) {
            payload["runtimeConfig"]["transport"]["bpm"] = json!(60 + self.rng.below(120));
        }
        let mut patch = split_local_system_patch_documents(&payload).unwrap().patch;
        if load == Load::Other {
            // The poly Sequencer keeps its rows, so its lanes keep one pitch each.
            let layers: &[usize] = if self.poly {
                &[0, 1, 2, 4]
            } else {
                &[0, 1, 2, 4, 5]
            };
            let first = layers[self.rng.below(layers.len() as u64) as usize];
            let second = layers[self.rng.below(layers.len() as u64) as usize];
            let links = &mut patch["runtimeConfig"]["layers"];
            let rows = links[first]["link"]["mapping"].take();
            links[first]["link"]["mapping"] = links[second]["link"]["mapping"].take();
            links[second]["link"]["mapping"] = rows;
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
            self.runner.apply_store_result(result).unwrap();
        }
        self.keyboard.clear();
        self.armed = [None; GRID_WIDTH * GRID_HEIGHT];
        self.runner.transpose.enabled[PLAIN] = false;
        let held = self.runner.held_keys.held_count();
        assert_eq!(held, 0, "{at}: a patch load leaves {held} keys held");
        let messages = self.runner.messages_without_snapshot().unwrap();
        self.hear(at, &messages);
        for layer in 0..KEYS_LAYERS {
            let tiles = self.runner.layers[layer].engine.model().unwrap().tiles;
            self.lit[layer].copy_from_slice(&tiles);
        }
        if self.runner.transport.transport != RuntimeTransportState::Playing {
            self.input(at, json!({ "type": "button_s", "pressed": true }));
        }
    }
}
