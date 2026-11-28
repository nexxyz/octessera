//! The rarer events every seed meets at fixed steps.

use super::super::*;
use super::changes::{menu_number, menu_pick, menu_pick_value, x_binding, CHANGED};
use super::setup::{instrument, pinned, LOOPER, PLAIN_SLOT, SEQUENCER};
use super::{Run, STEP, TILES};

impl Run {
    /// Every seed meets the rarer events at fixed steps: a Notes In key on each slot, Notes Thru
    /// turned off and on under them, their key-ups, a long Off Delay, a long Retrig, an X binding
    /// on Lanes or Arp Mode, a chord, echoes of keys the slots hold, a new Root under the
    /// Sampler's lit tiles, a quantized tile tapped twice on a scan, layers 1 to 3 picked again
    /// as Keys, layers 2 and 3 alone on Hold Synths, straight swing, and once a One-Shot press that
    /// lands on a slot gone Hold.
    pub(super) fn scheduled(&mut self, step: usize) {
        let at = format!("{step}#");
        if step == 20 {
            self.check_keys(&at, true);
            self.one_shot_turning_hold(&at, step);
        }
        let phase = (step + self.seed as usize * 7) % 40;
        if ![3, 4, 5, 8, 10, 15, 20, 25, 28, 30, 33, 36, 38].contains(&phase) {
            return;
        }
        self.check_keys(&at, true);
        let layer = CHANGED[self.rng.below(CHANGED.len() as u64) as usize];
        let prefix = format!("layers.{layer}.link.mapping");
        match phase {
            // Each slot back on its own, unmuted instrument, the FM cutting at a note-off, the
            // Sequencer playing every tile with no Arp, then a key on each.
            3 => {
                for (field, value) in [("triggerProbabilityMode", "full"), ("arp.mode", "none")] {
                    let key = format!("layers.{SEQUENCER}.link.{field}");
                    menu_pick_value(&mut self.runner, &key, value);
                }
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
            // Notes Thru off ends only the keys it forwarded, as the menu turns it off.
            4 => {
                for on in [false, true] {
                    let runner = &mut self.runner;
                    runner.menu.rebuild(runner.menu_config());
                    if runner.menu.set_bool_value_for_key("midi.notesThru", on) {
                        runner.apply_or_schedule_menu_key("midi.notesThru").unwrap();
                    }
                    let messages = self.runner.messages_without_snapshot().unwrap();
                    self.hear(&at, &messages);
                }
            }
            5 => {
                for (channel, note) in self.runner.keyboard_keys() {
                    self.notes_in(&at, channel, note, 0);
                }
            }
            8 => self.alone_on_a_hold_synth(&at, step),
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
            // Layers 1 to 3 picked again as Keys, so each drains what its lit tiles held.
            28 => self.pick_keys_again(&at, step),
            36 => self.retap_on_a_scan(&at, step),
            38 => {
                menu_number(&mut self.runner, "transport.swingA", 4);
                menu_number(&mut self.runner, "transport.swingB", 4);
            }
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

    /// After the last step, two tiles of layer 3 on the Hold Sampler, with an On Delay of one
    /// step, pressed through an Up Arp at step quantize and let go a step later, so the release
    /// comes at a layer step while their turns still wait or fall due: no turn may sound after its
    /// tile's release.
    pub(super) fn arp_tiles_let_go_a_step_later(&mut self, step: usize) {
        let at = "arp";
        if self.runner.transport.transport != RuntimeTransportState::Playing {
            self.input(at, json!({ "type": "button_s", "pressed": true }));
        }
        let runner = &mut self.runner;
        for row in ["activate", "stable", "deactivate"] {
            menu_pick(runner, &format!("layers.2.link.mapping.{row}.slot"), 3);
            menu_number(
                runner,
                &format!("layers.2.link.mapping.{row}.retriggerCount"),
                0,
            );
        }
        menu_pick(runner, "layers.2.link.mapping.activate.action", 1);
        menu_pick(runner, "layers.2.link.mapping.stable.action", 0);
        menu_number(runner, "layers.2.link.mapping.activate.delaySteps", 1);
        menu_number(runner, "layers.2.link.mapping.deactivate.delaySteps", 0);
        for (field, value) in [
            ("link.scanMode", "none"),
            ("link.triggerProbabilityMode", "full"),
            ("link.arp.mode", "up"),
            ("link.arp.source", "held"),
            ("build.behaviorConfig.quantize", "step"),
        ] {
            menu_pick_value(runner, &format!("layers.2.{field}"), value);
        }
        menu_pick_value(runner, "instruments.2.type", "sampler");
        menu_pick_value(runner, "instruments.2.noteBehavior", "hold");
        if runner.instrument_muted(2) {
            runner.toggle_instrument_mute(2);
        }
        self.darken_row(at, 2, 6, step);
        let tiles = [GRID_WIDTH * 6, GRID_WIDTH * 6 + 1];
        for lit in [true, false] {
            for index in tiles {
                self.set_tile(at, 2, index, lit, step);
            }
            for offset in 0..STEP {
                self.pulse(&format!("{at}{offset}"));
            }
        }
        for offset in 0..STEP * 3 {
            self.pulse(&format!("{at}{offset}"));
        }
    }

    /// On a scanning Keys layer at step quantize a tap previews its tile's note at once but darkens
    /// it only at the next step, where the scan plays no Off for it, so its finger-up must end the
    /// preview itself; a second tap while the tile is lit does the same. Layer 1 is set up for it
    /// first, in poly lanes, and its tile sits in a row of its own.
    fn retap_on_a_scan(&mut self, at: &str, step: usize) {
        let runner = &mut self.runner;
        menu_pick_value(runner, "layers.0.build.behaviorConfig.quantize", "step");
        // No Delay or Retrig, so a finger-up's Off plays at once.
        for row in ["activate", "stable", "deactivate"] {
            let mapping = format!("layers.0.link.mapping.{row}");
            menu_pick(runner, &format!("{mapping}.slot"), 1);
            menu_number(runner, &format!("{mapping}.delaySteps"), 0);
            menu_number(runner, &format!("{mapping}.retriggerCount"), 0);
        }
        menu_pick(runner, "layers.0.link.mapping.activate.action", 1);
        menu_pick_value(runner, "instruments.0.type", "synth");
        menu_pick_value(runner, "instruments.0.noteBehavior", "hold");
        for (field, value) in [
            ("scanMode", "scanning"),
            ("scanUnit", "1/16"),
            ("arp.mode", "none"),
            ("triggerProbabilityMode", "full"),
            ("scanAxis", "columns"),
            ("scanSections", "1"),
            ("scanLanes", "poly"),
        ] {
            menu_pick_value(runner, &format!("layers.0.link.{field}"), value);
        }
        for (key, on) in [
            ("layers.0.link.notePreview", true),
            ("layers.0.link.x.pitch.enabled", false),
        ] {
            runner.menu.rebuild(runner.menu_config());
            if runner.menu.set_bool_value_for_key(key, on) {
                runner.apply_or_schedule_menu_key(key).unwrap();
            }
        }
        self.darken_row(at, 0, 5, step);
        let index = GRID_WIDTH * 5 + 2;
        self.set_tile(at, 0, index, true, step);
        self.set_tile(at, 0, index, false, step);
        for offset in 0..96 {
            if self.runner.layers[0].engine.model().unwrap().tiles[index] {
                break;
            }
            self.pulse(&format!("{at}{offset}"));
        }
        let (before, lines) = (self.runner.held_keys.keys_of(0), self.sinks.lines.len());
        self.set_tile(at, 0, index, true, step);
        // The press previews only if it sounds anything; else the scan may have struck the key.
        let preview = self
            .runner
            .held_keys
            .keys_of(0)
            .into_iter()
            .find(|key| !before.contains(key))
            .filter(|_| self.sinks.lines.len() > lines)
            .map(|(_, sound, ..)| super::voice_name(&sound));
        // Only a held preview waits for the finger-up; one with a length ends by itself.
        let sounding = preview
            .as_ref()
            .map(|voice| self.sinks.open_count(voice))
            .filter(|open| *open > 0);
        self.set_tile(at, 0, index, false, step);
        // The finger-up ends the preview the second press sounded.
        if let (Some(voice), Some(sounding), true) = (preview, sounding, self.checks) {
            let open = self.sinks.open_count(&voice);
            assert!(
                open < sounding,
                "{at}: the finger-up leaves {voice} sounding {open} times, as before it"
            );
        }
        // A lap in poly lanes, whose Offs alone end the lanes' notes, then back to mono lanes
        // unless the seed keeps layer 1 in poly lanes.
        for offset in 0..GRID_WIDTH as u32 * 6 {
            self.pulse(&format!("{at}lap{offset}"));
        }
        if !pinned(self.seed, 0) {
            menu_pick_value(&mut self.runner, "layers.0.link.scanLanes", "mono");
        }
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

    /// A Sampler tile held through a new Root, its press repeated by a Retrig, so a Hold slot
    /// strikes its held key again: the Root drains the old pitch at once, as the tile's later
    /// release names the new one.
    fn root_under_a_held_tile(&mut self, at: &str, step: usize) {
        let index = GRID_WIDTH * 7;
        self.darken_row(at, 2, 7, step);
        let retrig = "layers.2.link.mapping.activate.retriggerCount";
        let before = self.runner.layers[2].link.activate_timing.retrigger_count;
        menu_number(&mut self.runner, retrig, 1);
        self.set_tile(at, 2, index, true, step);
        for offset in 0..12 {
            self.pulse(&format!("{at}{offset}"));
        }
        menu_number(&mut self.runner, retrig, i32::from(before));
        let root = ["C", "D", "E", "F#", "A"][self.rng.below(5) as usize];
        menu_pick_value(&mut self.runner, "layers.2.link.pitch.root", root);
        for offset in 0..12 {
            self.pulse(&format!("{at}{offset}"));
        }
        self.set_tile(at, 2, index, false, step);
    }

    /// Layers 1, 2 and 3 picked again as Keys, so the drain alone ends what their lit tiles held;
    /// layers 1 (unless it scans in poly lanes) and 3 first play a step on their own slots, the
    /// Hold Synth of slot 1 and the Sampler of slot 3, each with a tile lit, so those drains reach
    /// the Sequencer's slot and the Sampler too.
    fn pick_keys_again(&mut self, at: &str, step: usize) {
        let homes = [(0, "synth"), (2, "sampler")];
        for (layer, kind) in homes
            .into_iter()
            .filter(|(layer, _)| !pinned(self.seed, *layer))
        {
            let runner = &mut self.runner;
            for row in ["activate", "stable", "deactivate"] {
                let key = format!("layers.{layer}.link.mapping.{row}.slot");
                menu_pick(runner, &key, layer as u64 + 1);
            }
            menu_pick_value(runner, &format!("instruments.{layer}.type"), kind);
            menu_pick_value(runner, &format!("instruments.{layer}.noteBehavior"), "hold");
        }
        let messages = self.runner.messages_without_snapshot().unwrap();
        self.hear(at, &messages);
        for (layer, _) in homes {
            if !pinned(self.seed, layer) && !self.lit[layer].contains(&true) {
                self.set_tile(at, layer, GRID_WIDTH * 4, true, step);
            }
        }
        for offset in 0..STEP {
            self.pulse(&format!("{at}{offset}"));
        }
        for layer in (0..3).filter(|layer| !pinned(self.seed, *layer)) {
            let runner = &mut self.runner;
            runner.select_layer_behavior(layer, "sequencer").unwrap();
            runner.select_layer_behavior(layer, "keys").unwrap();
            self.lit[layer] = [false; GRID_WIDTH * GRID_HEIGHT];
        }
    }

    /// Layers 2 and 3 each plainly alone on a Hold Synth no other layer plays from the start, slots
    /// 2 and 4, with no Delay or Retrig and X Pitch on, layer 1 and the Looper sent back to their
    /// own slots if they moved there, the lit tiles let go for a step and pressed again, so the
    /// settled ones must hold their pitches.
    fn alone_on_a_hold_synth(&mut self, at: &str, step: usize) {
        for (layer, slot) in [(1, 1), (2, 3)] {
            let runner = &mut self.runner;
            let prefix = format!("layers.{layer}.link");
            for row in ["activate", "stable", "deactivate"] {
                menu_pick(runner, &format!("{prefix}.mapping.{row}.slot"), slot + 1);
            }
            menu_pick(runner, &format!("{prefix}.mapping.activate.action"), 1);
            menu_pick(runner, &format!("{prefix}.mapping.stable.action"), 0);
            for row in ["activate", "stable", "deactivate"] {
                let mapping = format!("{prefix}.mapping.{row}");
                menu_number(runner, &format!("{mapping}.retriggerCount"), 0);
                menu_number(runner, &format!("{mapping}.delaySteps"), 0);
            }
            for (field, value) in [
                ("scanMode", "none"),
                ("arp.mode", "none"),
                ("triggerProbabilityMode", "full"),
            ] {
                menu_pick_value(runner, &format!("{prefix}.{field}"), value);
            }
            menu_pick_value(runner, &format!("instruments.{slot}.type"), "synth");
            menu_pick_value(runner, &format!("instruments.{slot}.noteBehavior"), "hold");
            if runner.instrument_muted(slot as usize) {
                runner.toggle_instrument_mute(slot as usize);
            }
            let mods = &mut runner.layers[layer].param_mods;
            mods.x
                .iter_mut()
                .chain(&mut mods.y)
                .for_each(|binding| *binding = None);
        }
        // Layer 1 and the Looper back on their own slots if they moved onto these.
        for (layer, home) in [(0, 0), (LOOPER, 4)] {
            if [1, 3].iter().any(|slot| self.plays(layer, *slot)) {
                for row in ["activate", "stable", "deactivate"] {
                    let key = format!("layers.{layer}.link.mapping.{row}.slot");
                    menu_pick(&mut self.runner, &key, home + 1);
                }
            }
        }
        // X Pitch on, so each tile of a row plays its own pitch.
        for layer in [1, 2] {
            let runner = &mut self.runner;
            let key = format!("layers.{layer}.link.x.pitch.enabled");
            runner.menu.rebuild(runner.menu_config());
            if runner.menu.set_bool_value_for_key(&key, true) {
                runner.apply_or_schedule_menu_key(&key).unwrap();
            }
            menu_number(runner, &format!("layers.{layer}.link.x.pitch.steps"), 1);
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

    /// Layers 2 and 3, alone on their Hold Synths, also light the dark tiles of a row the frames
    /// leave dark, and once their On Delay is out, with nothing else of theirs still waiting, every
    /// one of those tiles holds its key.
    fn row_alone(&mut self, at: &str, step: usize) {
        // Their Notes In keys let up and their waiting events played out first, so both play alone
        // with nothing of theirs still waiting.
        for (channel, note) in self.runner.keyboard_keys() {
            if [1, 3].contains(&channel) {
                self.notes_in(at, channel, note, 0);
            }
        }
        for offset in 0..32 * STEP {
            if [1, 2]
                .iter()
                .all(|layer| self.runner.delayed_link_events[*layer].is_empty())
            {
                break;
            }
            self.pulse(&format!("{at}wait{offset}"));
        }
        let mut wait = 0;
        let fresh = [1, 2].map(|layer| {
            let shown = self.runner.layers[layer].engine.model().unwrap().tiles;
            (GRID_WIDTH * 6..GRID_WIDTH * 7)
                .filter(|index| !self.lit[layer][*index] && !shown[*index])
                .collect::<Vec<_>>()
        });
        for (layer, tiles) in [1, 2].into_iter().zip(&fresh) {
            for index in tiles {
                self.set_tile(at, layer, *index, true, step);
            }
            let delay = u32::from(self.runner.layers[layer].link.activate_timing.delay_steps);
            wait = wait.max((delay + 2) * self.runner.step_pulses_for_layer(layer));
        }
        for offset in 0..wait {
            self.pulse(&format!("{at}row{offset}"));
        }
        self.forget_pitches();
        for (layer, tiles) in [1, 2].into_iter().zip(fresh) {
            let Some(slot) = self.plays_alone(layer) else {
                continue;
            };
            // A Retrig repeat or Off Delay still waiting may yet strike or end a key the row shares.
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
