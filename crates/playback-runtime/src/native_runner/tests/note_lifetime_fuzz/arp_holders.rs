//! What holds an Arp's turns, on layer 3 after the last step: under a poly scan each lane one turn a
//! note, and a Notes In key none of its own once its pad is cleared.

use super::super::*;
use super::changes::{clear_stamps, full_intensity};
use super::menu_edits::{menu_pick, menu_pick_value, number_if_shown};
use super::{Run, STEP};

/// The lit grid rows of the scan: one whole and one tile beside it, on one note.
const WHOLE: usize = 6;
const LONE: usize = 3;

impl Run {
    /// Three laps of a poly scan with every row on note on but Tile Off, over a whole lit lane and a
    /// lane with one tile, both on one note: the pool never holds more than one turn a lane.
    pub(super) fn arp_lanes_hold_one_turn(&mut self, step: usize) {
        let at = "arp lanes";
        for y in 0..GRID_HEIGHT {
            self.darken_row(at, 2, y, step);
        }
        let runner = &mut self.runner;
        clear_stamps(runner, 2);
        full_intensity(runner, 2);
        for row in ["activate", "stable"] {
            menu_pick(runner, &format!("layers.2.link.mapping.{row}.action"), 1);
        }
        for (field, value) in [
            ("scanMode", "scanning"),
            ("scanUnit", "1/16"),
            ("scanAxis", "columns"),
            ("scanSections", "1"),
            ("scanLanes", "poly"),
            ("arp.speed", "1/32"),
        ] {
            menu_pick_value(runner, &format!("layers.2.link.{field}"), value);
        }
        for field in ["xSteps", "ySteps"] {
            number_if_shown(runner, &format!("layers.2.link.pitch.{field}"), 0);
        }
        let lit = (0..GRID_WIDTH)
            .map(|x| GRID_WIDTH * WHOLE + x)
            .chain([GRID_WIDTH * LONE]);
        for index in lit.clone() {
            self.set_tile(at, 2, index, true, step);
        }
        let mut most = 0;
        for offset in 0..GRID_WIDTH as u32 * 6 * 3 {
            self.pulse(&format!("{at}{offset}"));
            let turns = self.runner.link_arp.pools[2]
                .iter()
                .map(|pool| pool.keys.len())
                .sum::<usize>();
            assert!(turns <= 2, "{at}{offset}: {turns} turns held by two lanes");
            most = most.max(turns);
        }
        assert_eq!(most, 2, "{at}: both lanes played");
        for index in lit {
            self.set_tile(at, 2, index, false, step);
        }
        menu_pick_value(&mut self.runner, "layers.2.link.scanMode", "none");
        for offset in 0..STEP * 2 {
            self.pulse(&format!("{at}dark{offset}"));
        }
    }

    /// A Notes In key on the only pad of its sample of the Hold Sampler, the pad cleared with an
    /// Assign tap while the key is down: its key-up leaves nothing of its layer in the Arp or
    /// held. Another layer's key on the slot may still wait for its Off in its Delay.
    pub(super) fn arp_key_outlives_its_pad(&mut self) {
        let at = "arp pad";
        menu_pick_value(&mut self.runner, "instruments.2.type", "sampler");
        menu_pick_value(&mut self.runner, "instruments.2.noteBehavior", "hold");
        self.runner.layers[2].link.activate.slot = 2;
        self.runner.refresh_all_layer_links();
        for (channel, note) in self.keyboard.clone() {
            self.notes_in(at, channel, note, 0);
        }
        let sample_pads = |run: &Self| {
            let assignments = run.runner.instruments[2].sample_assignments.iter();
            let first = assignments.filter(|assigned| assigned.voice == 0);
            first
                .map(|assigned| assigned.pad.tile())
                .collect::<Vec<_>>()
        };
        let clear = |run: &mut Self| {
            // A pad with other Pad values takes the new ones first and is cleared by the next tap.
            while let Some((x, y)) = sample_pads(run).first().copied() {
                run.runner.handle_sample_assignment_grid_press(2, 0, x, y);
            }
        };
        clear(self);
        self.runner.handle_sample_assignment_grid_press(2, 0, 7, 7);
        self.notes_in(at, 2, realtime_engine::synth::SAMPLER_FIRST_NOTE, 100);
        for offset in 0..STEP {
            self.pulse(&format!("{at}{offset}"));
        }
        clear(self);
        for offset in 0..STEP {
            self.pulse(&format!("{at}cleared{offset}"));
        }
        self.notes_in(at, 2, realtime_engine::synth::SAMPLER_FIRST_NOTE, 0);
        for offset in 0..STEP {
            self.pulse(&format!("{at}up{offset}"));
        }
        let pool = &self.runner.link_arp.pools[2][2];
        let turning = pool.keys.iter().chain(&pool.covered);
        let turning = turning.map(|key| key.press.key.note).collect::<Vec<_>>();
        assert!(
            turning.is_empty(),
            "{at}: the key let up leaves {turning:?} in the Arp"
        );
        let held = (self.runner.held_keys.keys_of(2).into_iter())
            .filter(|(_, _, holds, (layer, _), ..)| *holds && layer.is_none_or(|layer| layer == 2))
            .map(|(pitch, ..)| pitch)
            .collect::<Vec<_>>();
        assert!(held.is_empty(), "{at}: the key let up leaves {held:?} held");
    }
}
