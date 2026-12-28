//! The rarer events every seed meets at fixed steps.

use super::super::*;
use super::changes::{
    clear_stamps, free_scan, full_intensity, paint_stamp, set_x_binding, x_binding, CHANGED,
};
use super::menu_edits::{
    menu_bool, menu_number, menu_pick, menu_pick_value, number_if_shown, place_layer,
};
use super::setup::{
    instrument, pinned, random_note_stamp, LOOPER, PLAIN_SLOT, SEQUENCER, WANDERER,
};
use super::{Run, STEP};

impl Run {
    /// Every seed meets the rarer events at fixed steps: a Notes In key on each slot, Notes Thru
    /// turned off and on under them, their key-ups, a late Delay Stamp painted on tiles, a long
    /// Retrig, an X binding on Lanes or Arp Mode, a chord, echoes of keys the slots hold, a new Root under the
    /// Sampler's lit tiles, a quantized tile tapped twice on a scan, layers 1 to 3 picked again
    /// as Keys, layers 2 and 3 alone on Hold Synths, straight swing, and once each a One-Shot
    /// press that lands on a slot gone Hold, a MIDI Stop, Clear Loop under a keyboard key, a
    /// Pause, a MIDI Start and a Continue while playing and three resyncs, the second on the
    /// wanderer and the third on the Looper, on a Hold Sampler with a loop that lights a replayed
    /// tile wherever the resync lands; twice a round of the Launch page's actions and a Launch Layer and a
    /// Restart Layer under keys just pressed; and Always Note Off off with
    /// every trigger dropped until the Off rows go back, another patch loaded, and the Drum turned
    /// MIDI Drum until the slots go home.
    pub(super) fn scheduled(&mut self, step: usize) {
        let at = format!("{step}#");
        if [20, 40, 50, 60, 70, 80, 90, 110, 120, 130].contains(&step) {
            self.check_keys(&at, true);
        }
        match step {
            20 => self.one_shot_turning_hold(&at, step),
            // The catch-up read at step 39 struck a One-Shot MIDI Inst. note, so on the stalling
            // run a MIDI channel has sounded and the wire owes All Notes Off.
            40 => self.stop(&at, step, true),
            60 => self.clear_loop_under_a_keyboard_key(&at, step),
            50 => self.midi_start_or_continue(&at, true),
            70 => self.resync(&at, true, None),
            // The wanderer plays its slot directly.
            130 => self.resync(&at, true, Some(WANDERER)),
            150 => self.resync_a_covering_loop(&at, step),
            80 | 120 => self.launch_page(&at, step),
            90 => self.pause(&at),
            100 | 140 => self.start_over_under_keys(&at, step),
            110 => self.midi_start_or_continue(&at, false),
            _ => {}
        }
        let phase = (step + self.seed as usize * 7) % 40;
        if ![3, 4, 5, 8, 10, 13, 15, 18, 20, 23, 25, 28, 30, 33, 36, 38].contains(&phase) {
            return;
        }
        self.check_keys(&at, true);
        let layer = CHANGED[self.rng.below(CHANGED.len() as u64) as usize];
        let prefix = format!("layers.{layer}.link.delayStamps");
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
                    // A Drum has no Note Mode: it strikes.
                    if kind != "drum" {
                        menu_pick_value(runner, &format!("instruments.{slot}.noteBehavior"), mode);
                    }
                    if runner.instrument_muted(slot) {
                        runner.toggle_instrument_mute(slot);
                    }
                }
                menu_pick_value(&mut self.runner, "instruments.5.noteOff", "cut");
                self.restore_offs(&at);
                // A channel is its layer; the plain layer's stays its own. The Looper's plays the
                // Drum, a kick among its keys.
                menu_pick(
                    &mut self.runner,
                    &format!("layers.{LOOPER}.link.liveInst"),
                    4,
                );
                for channel in CHANGED.map(|layer| layer as u8) {
                    self.notes_in(&at, channel, 36 + channel, 100);
                }
                self.notes_in(&at, LOOPER as u8, 36, 100);
            }
            // Notes Thru off ends only the keys it forwarded, as the menu turns it off.
            4 => {
                for on in [false, true] {
                    menu_bool(&mut self.runner, "midi.notesThru", on);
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
                let mut stamp = 0;
                while stamp == 0 {
                    stamp = paint_stamp(&mut self.runner, &mut self.rng, layer);
                }
                let delay = 6 + self.rng.below(6);
                let key = format!("{prefix}.{}.delay", stamp - 1);
                menu_pick(&mut self.runner, &key, delay);
            }
            // Always Note Off off and every trigger dropped, so the Offs of keys still down are lost
            // too, until the layer is drained five steps later.
            13 if !pinned(self.seed, layer) => {
                let runner = &mut self.runner;
                let key = format!("layers.{layer}.link.alwaysNoteOff");
                menu_bool(runner, &key, false);
                let key = format!("layers.{layer}.link.triggerProbabilityMode");
                menu_pick_value(runner, &key, "zero");
            }
            18 => self.restore_offs(&at),
            // Another patch, then the Drum turned MIDI Drum until the slots go back home, with the
            // Looper's Live Inst back on it, so its live presses there send MIDI notes.
            23 => {
                self.load_other_patch(&at);
                menu_pick_value(&mut self.runner, "instruments.3.type", "midi_drum");
                menu_pick(
                    &mut self.runner,
                    &format!("layers.{LOOPER}.link.liveInst"),
                    4,
                );
            }
            15 => {
                let retrig = 4 + self.rng.below(5) as i32;
                let key = format!("{prefix}.{}.retriggerCount", self.rng.below(4));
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
                set_x_binding(&mut self.runner, layer, 0, Some(binding));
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

    /// Every changed layer's Off row back to note off on its On row's instrument, and Always
    /// Note Off on, through the menu. Until then such a layer leaves its keys sounding by design; a
    /// row put back drains the layer, which ends them, and with Always Note Off off the Off row is
    /// turned off and on again for that drain.
    pub(super) fn restore_offs(&mut self, at: &str) {
        for layer in CHANGED
            .into_iter()
            .filter(|layer| !pinned(self.seed, *layer))
        {
            let runner = &mut self.runner;
            let prefix = format!("layers.{layer}.link");
            let row = format!("{prefix}.mapping.deactivate");
            let key = format!("{prefix}.alwaysNoteOff");
            if menu_bool(runner, &key, true) {
                menu_pick_value(runner, &format!("{row}.action"), "none");
            }
            menu_pick_value(runner, &format!("{row}.action"), "note_off");
            let link = &runner.layers[layer].link;
            if link.deactivate.slot != link.activate.slot && link.activate.slot < INSTRUMENT_COUNT {
                let slot = link.activate.slot as u64;
                menu_pick(runner, &format!("{row}.slot"), slot + 1);
            }
        }
        let messages = self.runner.messages_without_snapshot().unwrap();
        self.hear(at, &messages);
    }

    /// A Sampler press that ignores note-offs as a One-Shot, still waiting for its tile's Delay
    /// when the slot turns Hold, lands as a held key, which its tile's release must still end.
    fn one_shot_turning_hold(&mut self, at: &str, step: usize) {
        let runner = &mut self.runner;
        place_layer(runner, 2, 3);
        menu_pick(runner, "layers.2.link.mapping.activate.action", 1);
        menu_pick_value(runner, "layers.2.build.keys.quantize", "immediate");
        menu_pick_value(runner, "instruments.2.type", "sampler");
        menu_pick_value(runner, "instruments.2.noteBehavior", "oneshot");
        menu_pick_value(runner, "instruments.2.noteOff", "ignore");
        // A row the frames leave dark, so no other tile shares the key, its first tile on a
        // Delay 1/2 stamp.
        let index = GRID_WIDTH * 6;
        clear_stamps(runner, 2);
        full_intensity(runner, 2);
        menu_pick_value(runner, "layers.2.link.delayStamps.0.delay", "1/2");
        runner.layers[2].link.delay_stamp_tiles[index] = 1;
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

    /// After the last step, two tiles of layer 3 on the Hold Sampler, on a Delay Stamp of half a
    /// step while pressed and on none when let go, pressed through an Up Arp at step quantize and
    /// let go a step later, so the release comes at a layer step while their turns still wait or
    /// fall due: no turn may sound after its tile's release.
    pub(super) fn arp_tiles_let_go_a_step_later(&mut self, step: usize) {
        let at = "arp";
        if self.runner.transport.transport != RuntimeTransportState::Playing {
            self.input(at, json!({ "type": "button_s", "pressed": true }));
        }
        // Its Off ends its keys.
        self.restore_offs(at);
        let runner = &mut self.runner;
        // No X binding moves its Root, which would drain the pool at each step.
        for slot in 0..2 {
            set_x_binding(runner, 2, slot, None);
        }
        place_layer(runner, 2, 3);
        menu_pick(runner, "layers.2.link.mapping.activate.action", 1);
        menu_pick(runner, "layers.2.link.mapping.stable.action", 0);
        clear_stamps(runner, 2);
        full_intensity(runner, 2);
        free_scan(runner, 2);
        menu_pick_value(runner, "layers.2.link.delayStamps.0.delay", "1/2");
        // In Stamp mode a tile with no note stamped plays nothing, so the layer maps by its scale.
        for (field, value) in [
            ("link.pitch.mode", "scale"),
            ("link.scanMode", "none"),
            ("link.triggerProbabilityMode", "full"),
            ("link.arp.mode", "up"),
            ("build.keys.quantize", "step"),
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
        // A Sampler tile with no pad stamped plays nothing and joins no pool, and the random
        // stamps may have cleared either tile, so with both bare the first gets a pad on the
        // assign page.
        let stamped = |run: &Run, index: usize| {
            let (x, y) = (index % GRID_WIDTH, index / GRID_WIDTH);
            let stamps = &run.runner.instruments[2].sample_assignments;
            stamps.iter().any(|stamp| stamp.pad.tile() == (x, y))
        };
        if !tiles.iter().any(|index| stamped(self, *index)) {
            let (x, y) = (tiles[0] % GRID_WIDTH, tiles[0] / GRID_WIDTH);
            self.runner.catch_up_menu();
            self.runner.handle_sample_assignment_grid_press(2, 0, x, y);
        }
        let pooled = |run: &Run| {
            run.runner.link_arp.pools[2]
                .iter()
                .flat_map(|pool| &pool.keys)
                .filter(|key| key.press.layer == Some(2))
                .filter_map(|key| {
                    let origin = usize::from(key.press.origin?);
                    tiles.contains(&origin).then_some((origin, key.press.pitch))
                })
                .collect::<std::collections::BTreeSet<_>>()
        };
        // Pressed, each stamped tile's pitch joined the pool, and no bare tile's, so the turns
        // this phase counts are theirs. Their Offs landed at the layer's first step after the
        // release: no turn of theirs is left.
        for lit in [true, false] {
            for index in tiles {
                self.runner.layers[2].link.delay_stamp_tiles[index] = u8::from(lit);
                self.set_tile(at, 2, index, lit, step);
            }
            // The press lands within a step and its Delay takes half of one more.
            for offset in 0..STEP.max(self.runner.step_pulses_for_layer(2) * 3 / 2) {
                self.pulse(&format!("{at}{offset}"));
            }
            let expected = tiles
                .into_iter()
                .filter(|index| lit && stamped(self, *index))
                .filter_map(|index| self.pitch_of(2, index))
                .collect();
            // Tiles of one pitch on one pad share a key, so the pool holds it once.
            let pooled = pooled(self);
            let pitches = pooled
                .iter()
                .map(|(_, pitch)| *pitch)
                .collect::<std::collections::BTreeSet<_>>();
            let bare = pooled.iter().filter(|(tile, _)| !stamped(self, *tile));
            assert!(
                pitches == expected && bare.count() == 0 && pitches.is_empty() != lit,
                "{at}: layer 3's Arp pool holds tiles and pitches {pooled:?}, not {expected:?}, \
                 lit: {lit}"
            );
        }
        for offset in 0..STEP * 3 {
            self.pulse(&format!("{at}{offset}"));
        }
    }

    /// On a scanning Keys layer at step quantize a tap previews its tile's note at once but darkens
    /// it only at the next step, where the scan plays no Off for it, so its finger-up must end the
    /// preview itself; a second tap while the tile is lit does the same. Layer 1 is set up for it
    /// first, in poly lanes, in Stamp mode with each lane stamped whole with one note or not at
    /// all, as a player stamps a poly scan, and its tile sits in a row of its own.
    fn retap_on_a_scan(&mut self, at: &str, step: usize) {
        let runner = &mut self.runner;
        menu_pick_value(runner, "layers.0.build.keys.quantize", "step");
        // No Delay or Retrig, so a finger-up's Off plays at once.
        place_layer(runner, 0, 1);
        clear_stamps(runner, 0);
        full_intensity(runner, 0);
        free_scan(runner, 0);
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
        if runner.layers[0].link.note_stamps.mode == NoteMode::Stamp {
            // Each row, a lane of the column scan, takes its first tile's stamp whole, as Shift +
            // press on Assign stamps it; a row already all that stamp clears whole.
            for y in 0..GRID_HEIGHT {
                let stamps = &mut runner.layers[0].link.note_stamps;
                stamps.selected = stamps.tiles[y * GRID_WIDTH]
                    .or_else(|| random_note_stamp(&mut self.rng, 100))
                    .unwrap();
                runner.display.ui.shift_held = true;
                runner.catch_up_menu();
                runner.handle_note_stamp_grid_press(0, 0, y);
                runner.display.ui.shift_held = false;
            }
        }
        menu_bool(runner, "layers.0.link.notePreview", true);
        number_if_shown(runner, "layers.0.link.pitch.xSteps", 0);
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
        for offset in 0..self.runner.step_pulses_for_layer(layer).max(12) {
            self.pulse(&format!("{at}{offset}"));
        }
    }

    /// A Sampler tile held through a new Root, its press repeated by a Retrig, so a Hold slot
    /// strikes its held key again: the Root drains the old pitch at once, as the tile's later
    /// release names the new one. Layer 3 maps by scale for it, so the Root moves its pitch.
    fn root_under_a_held_tile(&mut self, at: &str, step: usize) {
        menu_pick_value(&mut self.runner, "layers.2.link.pitch.mode", "scale");
        let index = GRID_WIDTH * 7;
        self.darken_row(at, 2, 7, step);
        let retrig = "layers.2.link.delayStamps.3.retriggerCount";
        let link = &self.runner.layers[2].link;
        let (before, stamp) = (
            link.delay_stamps[3].retrigger_count,
            link.delay_stamp_tiles[index],
        );
        menu_number(&mut self.runner, retrig, 1);
        self.runner.layers[2].link.delay_stamp_tiles[index] = 4;
        self.set_tile(at, 2, index, true, step);
        for offset in 0..12 {
            self.pulse(&format!("{at}{offset}"));
        }
        menu_number(&mut self.runner, retrig, i32::from(before));
        self.runner.layers[2].link.delay_stamp_tiles[index] = stamp;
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
            place_layer(runner, layer, layer as u64 + 1);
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
            runner.catch_up_menu();
            runner.select_layer_behavior(layer, "sequencer").unwrap();
            runner.select_layer_behavior(layer, "keys").unwrap();
            self.lit[layer] = [false; GRID_WIDTH * GRID_HEIGHT];
        }
        self.lift_fingers(at);
    }
}
