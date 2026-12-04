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
    /// Another patch through the store: two layers trade their rows and one turns its scan on or
    /// off.
    Other,
}

impl Run {
    /// Stop, Pause, Panic, a One-Shot press while stopped, a Notes In key, chord or echo, a
    /// Looper punch or a patch load. Anything that drains first checks the held keys.
    pub(super) fn transport_or_midi(&mut self, step: usize) {
        let at = format!("{step}!");
        self.check_keys(&at, true);
        match self.rng.below(14) {
            0 => {
                let messages = self.runner.send(HostMessage::TransportStop).unwrap();
                self.hear(&at, &messages);
                self.assert_after_stop(&at);
                self.unsettle(true);
                let x = self.rng.below(8) as usize;
                self.set_tile(&at, 0, x, true, step);
                self.clock += std::time::Duration::from_millis(400);
                self.runner.test_set_display_time(self.clock);
                self.input(&at, json!({ "type": "button_s", "pressed": true }));
                // Stop ended every key, and a Keys tile pressed while stopped stays silent on Play;
                // only a Note Preview press still under its finger keeps sounding through it.
                let live_keys = &self.runner.live_keys;
                let pressed = (0..INSTRUMENT_COUNT as u8)
                    .flat_map(|slot| {
                        let keys = self.runner.held_keys.keys_of(slot);
                        keys.into_iter().map(move |key| (slot, key))
                    })
                    .filter(|(slot, (pitch, sound, holds, (layer, _), _, _))| {
                        *holds
                            && *layer == Some(0)
                            && !live_keys
                                .iter()
                                .any(|key| key.holds(*slot, *pitch, sound.pad()))
                    })
                    .collect::<Vec<_>>();
                assert!(pressed.is_empty(), "{at}: Play sounds {pressed:?}");
            }
            1 => {
                self.input(&at, json!({ "type": "button_s", "pressed": true }));
                self.assert_after_pause(&at);
                self.unsettle(true);
                self.input(&at, json!({ "type": "button_s", "pressed": true }));
            }
            2 => {
                self.runner
                    .execute_platform_action(crate::native_menu::PlatformAction::MidiPanic)
                    .unwrap();
                let held = self.holding_keys();
                assert!(held.is_empty(), "{at}: Panic leaves {held:?} held");
                self.unsettle(true);
                let messages = self.runner.messages_without_snapshot().unwrap();
                self.hear(&at, &messages);
            }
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
            _ => {}
        }
    }

    /// Every key held down, as (slot, pitch, pad).
    fn holding_keys(&self) -> Vec<(u8, u8, Option<u8>)> {
        (0..INSTRUMENT_COUNT as u8)
            .flat_map(|slot| {
                let keys = self.runner.held_keys.keys_of(slot).into_iter();
                keys.filter(|(_, _, holds, ..)| *holds)
                    .map(move |(pitch, sound, ..)| (slot, pitch, sound.pad()))
            })
            .collect()
    }

    /// Stop cuts: no key stays held, nor any live key down, a finger's or a keyboard's.
    fn assert_after_stop(&self, at: &str) {
        if self.runner.transport.transport != RuntimeTransportState::Stopped {
            return;
        }
        let held = self.holding_keys();
        let live = self.runner.live_key_fingers().collect::<Vec<_>>();
        assert!(
            held.is_empty() && live.is_empty(),
            "{at}: Stop leaves {held:?} held and live keys {live:?} down"
        );
    }

    /// Pause rings out: the only keys still held are those a live key down on a layer without
    /// an Arp holds.
    fn assert_after_pause(&self, at: &str) {
        if self.runner.transport.transport != RuntimeTransportState::Paused {
            return;
        }
        let runner = &self.runner;
        let unheld = self
            .holding_keys()
            .into_iter()
            .filter(|(slot, pitch, pad)| {
                !runner.live_keys.iter().any(|key| {
                    key.holds(*slot, *pitch, *pad)
                        && runner.layers[key.layer].link.arp.mode == ArpMode::None
                })
            })
            .collect::<Vec<_>>();
        assert!(unheld.is_empty(), "{at}: Pause leaves {unheld:?} held");
    }

    /// A keyboard key: half the time one that is down goes up, else a new one comes down.
    fn notes_in_key(&mut self, at: &str) {
        let down = self.runner.keyboard_keys();
        if !down.is_empty() && self.rng.chance(50) {
            let (channel, note) = down[self.rng.below(down.len() as u64) as usize];
            self.notes_in(at, channel, note, 0);
        } else {
            // A channel is its layer; the plain layer's stays its own.
            let channel = CHANGED[self.rng.below(CHANGED.len() as u64) as usize] as u8;
            let note = 48 + self.rng.below(24) as u8;
            self.notes_in(at, channel, note, 100);
        }
    }

    /// The echo of a note-off this runtime sent: a key-up of a key `slot` holds but no keyboard
    /// key pressed, which releases nothing.
    pub(super) fn echo(&mut self, at: &str, slot: u8) {
        let held = self.runner.held_keys.held(slot);
        if held.is_empty() {
            return;
        }
        let pitch = held[self.rng.below(held.len() as u64) as usize];
        if !self.runner.keyboard_sounds().contains(&(slot, pitch)) {
            self.midi_note(at, slot, pitch, 0);
        }
    }

    /// More keys than a slot's table holds, down at once on a Hold Synth and let up right after:
    /// the table makes room by letting go of its oldest keys, so it ends up near full with the
    /// newest key among them. Not always the 64 newest, nor exactly 64: an old key transposed onto
    /// a chord key's voice takes that key with it when it goes, as two keys that share a voice end
    /// together.
    pub(super) fn chord(&mut self, at: &str) {
        let hold_synth = |instrument: &NativeInstrumentSlot| {
            instrument.kind == InstrumentType::Synth
                && instrument.note_behavior == NoteBehavior::Hold
        };
        // A channel is its layer: one but the plain layer whose Live Inst is a Hold Synth, with no
        // Arp or Retrig.
        let Some((channel, slot)) = CHANGED.into_iter().find_map(|layer| {
            let link = &self.runner.layers[layer].link;
            let slot = link.live_target()?;
            (hold_synth(&self.runner.instruments[slot])
                && link.arp.mode == ArpMode::None
                && link.activate.timing.retrigger_count == 0)
                .then_some((layer as u8, slot as u8))
        }) else {
            return;
        };
        for note in 30..100 {
            self.notes_in(at, channel, note, 100);
        }
        let held = self.runner.held_keys.held(slot);
        assert!(
            (60..=64).contains(&held.len()) && held.contains(&99),
            "{at}: a 70-key chord leaves {held:?} held"
        );
        for note in 30..100 {
            self.notes_in(at, channel, note, 0);
        }
        self.counts.chords += 1;
    }

    /// Loads another patch: two layers trade their rows and one turns its scan on or off.
    pub(super) fn load_other_patch(&mut self, at: &str) {
        self.patch_load(at, Load::Other);
    }

    /// Loads a patch as `load` says; either way the load drains every key, so none stays held.
    /// The fingers on the real grid input let go first.
    fn patch_load(&mut self, at: &str, load: Load) {
        let fingers = self.fingers.clone();
        for (index, layer) in fingers {
            self.set_tile(at, layer, index, false, self.step);
        }
        if load == Load::Other {
            self.counts.other_loads += 1;
        }
        let mut payload = self.runner.config_payload();
        if self.rng.chance(30) {
            payload["runtimeConfig"]["transport"]["bpm"] = json!(60 + self.rng.below(120));
        }
        let mut patch = split_local_system_patch_documents(&payload).unwrap().patch;
        if load == Load::Other {
            // The poly layers keep their rows, so their lanes keep one pitch each.
            let layers = CHANGED
                .into_iter()
                .filter(|layer| !pinned(self.seed, *layer))
                .collect::<Vec<_>>();
            let first = layers[self.rng.below(layers.len() as u64) as usize];
            let second = layers[self.rng.below(layers.len() as u64) as usize];
            let links = &mut patch["runtimeConfig"]["layers"];
            for key in ["mapping", "liveInst"] {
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
            self.runner.apply_store_result(result).unwrap();
        }
        self.unsettle(true);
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
