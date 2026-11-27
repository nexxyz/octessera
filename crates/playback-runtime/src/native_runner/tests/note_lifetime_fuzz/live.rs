//! The fuzz's transport, Notes In and patch-load events, at random and on a fixed schedule.

use super::super::*;
use super::changes::{menu_number, menu_pick, menu_pick_value, x_binding, CHANGED};
use super::setup::{instrument, pinned, KEYS_LAYERS, LOOPER, PLAIN, PLAIN_SLOT};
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
        self.check_keys(&at);
        match self.rng.below(14) {
            0 => {
                let messages = self.runner.send(HostMessage::TransportStop).unwrap();
                self.hear(&at, &messages);
                self.unsettle(true);
                let x = self.rng.below(8) as usize;
                self.set_tile(&at, 0, x, true, step);
                self.clock += std::time::Duration::from_millis(400);
                self.runner.test_set_display_time(self.clock);
                self.input(&at, json!({ "type": "button_s", "pressed": true }));
            }
            1 => {
                self.input(&at, json!({ "type": "button_s", "pressed": true }));
                self.unsettle(true);
                self.input(&at, json!({ "type": "button_s", "pressed": true }));
            }
            2 => {
                self.runner
                    .execute_platform_action(crate::native_menu::PlatformAction::MidiPanic)
                    .unwrap();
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

    /// Every seed meets the rarer events at fixed steps: a Notes In key on each slot and its
    /// key-up, a long Off Delay, a long Retrig, an X binding on Lanes or Arp Mode, a chord, echoes
    /// of keys the slots hold, a new Root under the Sampler's lit tiles, a quantized tile tapped
    /// again on a scan, and once a One-Shot press that lands on a slot gone Hold.
    pub(super) fn scheduled(&mut self, step: usize) {
        let at = format!("{step}#");
        if step == 20 {
            self.check_keys(&at);
            self.one_shot_turning_hold(&at, step);
        }
        let phase = (step + self.seed as usize * 7) % 40;
        if ![3, 5, 10, 15, 20, 25, 30, 33, 36].contains(&phase) {
            return;
        }
        self.check_keys(&at);
        let layer = CHANGED[self.rng.below(CHANGED.len() as u64) as usize];
        let prefix = format!("layers.{layer}.link.mapping");
        match phase {
            // Each slot back on its own, unmuted instrument, the FM cutting at a note-off, then a
            // key on each.
            3 => {
                for slot in 0..6 {
                    let (kind, mode) = instrument(slot);
                    let runner = &mut self.runner;
                    menu_pick_value(runner, &format!("instruments.{slot}.type"), kind);
                    menu_pick_value(runner, &format!("instruments.{slot}.noteBehavior"), mode);
                    if runner.instrument_muted(slot) {
                        runner.toggle_instrument_mute(slot);
                    }
                }
                menu_pick_value(&mut self.runner, "instruments.5.noteOff", "cut");
                for channel in 0..6 {
                    self.notes_in(&at, channel, 36 + channel, 100);
                }
            }
            5 => {
                for (channel, note) in self.runner.keyboard_keys() {
                    self.notes_in(&at, channel, note, 0);
                }
            }
            10 if !pinned(self.seed, layer) => {
                let delay = 3 + self.rng.below(14) as i32;
                menu_number(
                    &mut self.runner,
                    &format!("{prefix}.deactivate.delaySteps"),
                    delay,
                );
            }
            15 => {
                let row = ["activate", "stable", "deactivate"][self.rng.below(3) as usize];
                let retrig = 4 + self.rng.below(5) as i32;
                let key = format!("{prefix}.{row}.retriggerCount");
                menu_number(&mut self.runner, &key, retrig);
            }
            20 => {
                let names = |all: &[&str]| all.iter().map(|name| (*name).to_string()).collect();
                let binding = if pinned(self.seed, 0) {
                    x_binding(0, "scanLanes", names(&["poly", "mono"]))
                } else {
                    let arp_modes = ArpMode::ALL.map(ArpMode::wire_name);
                    x_binding(layer, "arp.mode", names(&arp_modes))
                };
                let layer = if pinned(self.seed, 0) { 0 } else { layer };
                self.runner.layers[layer].param_mods.x[0] = Some(binding);
            }
            25 => self.chord(&at),
            30 => {
                for slot in [0, 1, 4, PLAIN_SLOT as u8] {
                    self.echo(&at, slot);
                }
            }
            33 => self.root_under_a_held_tile(&at, step),
            36 => self.retap_on_a_scan(&at, step),
            _ => {}
        }
        let messages = self.runner.messages_without_snapshot().unwrap();
        self.hear(&at, &messages);
    }

    /// A Sampler press that ignores note-offs as a One-Shot, still waiting for its On Delay when
    /// the slot turns Hold, lands as a held key, which its tile's release must still end.
    fn one_shot_turning_hold(&mut self, at: &str, step: usize) {
        let runner = &mut self.runner;
        for row in ["activate", "stable", "deactivate"] {
            menu_pick(runner, &format!("layers.2.link.mapping.{row}.slot"), 3);
        }
        menu_pick(runner, "layers.2.link.mapping.activate.action", 1);
        menu_pick_value(
            runner,
            "layers.2.build.behaviorConfig.quantize",
            "immediate",
        );
        menu_pick_value(runner, "instruments.2.type", "sampler");
        menu_pick_value(runner, "instruments.2.noteBehavior", "oneshot");
        menu_pick_value(runner, "instruments.2.noteOff", "ignore");
        menu_number(runner, "layers.2.link.mapping.activate.delaySteps", 1);
        menu_number(runner, "layers.2.link.mapping.deactivate.delaySteps", 0);
        // A row the frames leave dark, so no other tile shares the key.
        let index = GRID_WIDTH * 6;
        self.darken_row(at, 2, 6, step);
        self.set_tile(at, 2, index, true, step);
        menu_pick_value(&mut self.runner, "instruments.2.noteBehavior", "hold");
        // The press lands at the layer's next step, whatever its Step Rate.
        for offset in 0..96 {
            if self.runner.delayed_link_events[2].is_empty() {
                break;
            }
            self.pulse(&format!("{at}{offset}"));
        }
        self.set_tile(at, 2, index, false, step);
    }

    /// On a scanning Keys layer at step quantize a tapped tile lights only at the next step, so a
    /// second tap while it is lit previews its note, which its finger-up must still end. Layer 1
    /// is set up for it first, and its tile sits in a row of its own.
    fn retap_on_a_scan(&mut self, at: &str, step: usize) {
        let runner = &mut self.runner;
        menu_pick_value(runner, "layers.0.build.behaviorConfig.quantize", "step");
        for row in ["activate", "stable", "deactivate"] {
            menu_pick(runner, &format!("layers.0.link.mapping.{row}.slot"), 1);
        }
        menu_pick(runner, "layers.0.link.mapping.activate.action", 1);
        menu_pick_value(runner, "instruments.0.type", "synth");
        menu_pick_value(runner, "instruments.0.noteBehavior", "hold");
        for (field, value) in [
            ("scanMode", "scanning"),
            ("scanUnit", "1/16"),
            ("arp.mode", "none"),
            ("triggerProbabilityMode", "full"),
        ] {
            menu_pick_value(runner, &format!("layers.0.link.{field}"), value);
        }
        runner.menu.rebuild(runner.menu_config());
        if runner
            .menu
            .set_bool_value_for_key("layers.0.link.notePreview", true)
        {
            runner
                .apply_or_schedule_menu_key("layers.0.link.notePreview")
                .unwrap();
        }
        self.darken_row(at, 0, 5, step);
        let index = GRID_WIDTH * 5 + 2;
        self.set_tile(at, 0, index, true, step);
        self.set_tile(at, 0, index, false, step);
        for offset in 0..24 {
            if self.runner.layers[0].engine.model().unwrap().tiles[index] {
                break;
            }
            self.pulse(&format!("{at}{offset}"));
        }
        self.set_tile(at, 0, index, true, step);
        self.set_tile(at, 0, index, false, step);
    }

    /// Lets go of `layer`'s lit tiles in row `y` and plays a step, so the row starts dark.
    fn darken_row(&mut self, at: &str, layer: usize, y: usize, step: usize) {
        let row = GRID_WIDTH * y..GRID_WIDTH * (y + 1);
        if !self.lit[layer][row.clone()].contains(&true) {
            return;
        }
        let lit = row
            .filter(|index| self.lit[layer][*index])
            .collect::<Vec<_>>();
        for index in lit {
            self.set_tile(at, layer, index, false, step);
        }
        for offset in 0..12 {
            self.pulse(&format!("{at}{offset}"));
        }
    }

    /// A Sampler tile held through a new Root: the Root drains the old pitch at once, as the tile's
    /// later release names the new one.
    fn root_under_a_held_tile(&mut self, at: &str, step: usize) {
        let index = GRID_WIDTH * 7;
        self.darken_row(at, 2, 7, step);
        self.set_tile(at, 2, index, true, step);
        for offset in 0..12 {
            self.pulse(&format!("{at}{offset}"));
        }
        let root = ["C", "D", "E", "F#", "A"][self.rng.below(5) as usize];
        menu_pick_value(&mut self.runner, "layers.2.link.pitch.root", root);
        for offset in 0..12 {
            self.pulse(&format!("{at}{offset}"));
        }
        self.set_tile(at, 2, index, false, step);
    }

    /// A keyboard key: half the time one that is down goes up, else a new one comes down.
    fn notes_in_key(&mut self, at: &str) {
        let down = self.runner.keyboard_keys();
        if !down.is_empty() && self.rng.chance(50) {
            let (channel, note) = down[self.rng.below(down.len() as u64) as usize];
            self.notes_in(at, channel, note, 0);
        } else {
            let (channel, note) = (self.rng.below(6) as u8, 48 + self.rng.below(24) as u8);
            self.notes_in(at, channel, note, 100);
        }
    }

    /// The echo of a note-off this runtime sent: a key-up of a key `slot` holds but no keyboard
    /// key pressed, which releases nothing.
    fn echo(&mut self, at: &str, slot: u8) {
        let held = self.runner.held_keys.held(slot);
        if held.is_empty() {
            return;
        }
        let pitch = held[self.rng.below(held.len() as u64) as usize];
        if !self.runner.keyboard_keys().contains(&(slot, pitch)) {
            self.midi_note(at, slot, pitch, 0);
        }
    }

    /// More keys than a slot's table holds, down at once on a Hold Synth and let up right after:
    /// the table makes room by letting go of its oldest keys, so it ends up near full with the
    /// newest key among them. Not always the 64 newest, nor exactly 64: an old key transposed onto
    /// a chord key's voice takes that key with it when it goes, as two keys that share a voice end
    /// together.
    fn chord(&mut self, at: &str) {
        let hold_synth = |instrument: &NativeInstrumentSlot| {
            instrument.kind == InstrumentType::Synth
                && instrument.note_behavior == NoteBehavior::Hold
        };
        let Some(channel) = (0..6).find(|slot| hold_synth(&self.runner.instruments[*slot])) else {
            return;
        };
        let channel = channel as u8;
        for note in 30..100 {
            self.notes_in(at, channel, note, 100);
        }
        let held = self.runner.held_keys.held(channel);
        assert!(
            (60..=64).contains(&held.len()) && held.contains(&99),
            "{at}: a 70-key chord leaves {held:?} held"
        );
        for note in 30..100 {
            self.notes_in(at, channel, note, 0);
        }
    }

    /// Loads a patch as `load` says; either way the load drains every key, so none stays held.
    fn patch_load(&mut self, at: &str, load: Load) {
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
