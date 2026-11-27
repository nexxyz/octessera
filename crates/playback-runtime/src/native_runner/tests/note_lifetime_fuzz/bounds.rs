//! What must hold while the fuzz plays: no slot holds more keys than it has lit tiles and
//! pending events behind them, and the plain layer holds a key for every tile it lit.

use super::super::*;
use super::setup::{PLAIN_SLOT, WANDERER, WANDERER_SLOT};
use super::Run;
use crate::native_runner::held_keys::KeyEvent;
use std::collections::BTreeSet;

impl Run {
    /// Fails once a slot has held more keys than could still be ended for longer than its grace:
    /// each tile lit on a layer whose rows play the slot can hold one key, and so can each Notes
    /// In key down on it, each key a queued press or release names and each key an Arp holds. The
    /// wanderer's slot may hold no more notes than its lit rows and queued events. Runs after
    /// every step and before anything that drains, so a drain cannot hide a hung key.
    pub(super) fn check_bound(&mut self, at: &str) {
        for slot in 0..INSTRUMENT_COUNT {
            let held = self.runner.held_keys.held(slot as u8);
            let backing = if slot == WANDERER_SLOT {
                self.wanderer_notes()
            } else {
                self.backing(slot)
            };
            let since = &mut self.over_since[slot];
            if held.len() <= backing {
                *since = None;
                continue;
            }
            let start = *since.get_or_insert(self.pulses);
            let grace = self.grace_pulses(slot);
            assert!(
                self.pulses - start <= grace,
                "{at}: slot {slot} has held keys {held:?} with only {backing} behind them for {} \
                 pulses, more than its grace of {grace}",
                self.pulses - start,
            );
        }
    }

    /// The notes the wanderer's lit tiles and queued events can account for: its pitch follows
    /// the tile's row, so each lit row is at most one note.
    fn wanderer_notes(&self) -> usize {
        let lit = self.runner.layers[WANDERER].engine.model().unwrap().tiles;
        let rows = (0..GRID_HEIGHT)
            .filter(|y| (0..GRID_WIDTH).any(|x| lit[y * GRID_WIDTH + x]))
            .count();
        rows + self.runner.delayed_link_events[WANDERER].len()
    }

    fn plays(&self, layer: usize, slot: usize) -> bool {
        let link = &self.runner.layers[layer].link;
        [link.activate_slot, link.stable_slot, link.deactivate_slot].contains(&slot)
    }

    fn backing(&self, slot: usize) -> usize {
        let runner = &self.runner;
        let tiles: usize = (0..LAYER_COUNT)
            .filter(|layer| self.plays(*layer, slot))
            .map(|layer| {
                let model = runner.layers[layer].engine.model().unwrap();
                model.tiles.iter().filter(|tile| **tile).count()
            })
            .sum();
        let keyboard = self
            .keyboard
            .iter()
            .filter(|(channel, _)| usize::from(*channel) == slot)
            .count();
        let mut queued = BTreeSet::new();
        for event in runner
            .delayed_link_events
            .iter()
            .flatten()
            .flat_map(|entry| &entry.events.keys)
        {
            match event {
                KeyEvent::Press(press) if usize::from(press.slot) == slot => {
                    queued.insert((press.pitch, press.sound.pad()));
                }
                KeyEvent::Release {
                    slot: released,
                    pitch,
                    pad,
                    ..
                } if usize::from(*released) == slot => {
                    queued.insert((*pitch, *pad));
                }
                KeyEvent::ReleaseAll { slots } if slots & (1 << slot) != 0 => return usize::MAX,
                _ => {}
            }
        }
        let arp = runner
            .link_arp
            .keys
            .iter()
            .flatten()
            .filter(|press| usize::from(press.slot) == slot)
            .count();
        tiles + keyboard + queued.len() + arp
    }

    /// How long a slot may hold a key past its backing: a tile's release reaches the keys at its
    /// layer's next step, at its Step Rate or, on a scan, its Scan Unit, and a scan's Off comes
    /// one step after its bar leaves a lit tile. A Delay or Retrig adds nothing, since a queued
    /// release backs its key until it lands.
    fn grace_pulses(&self, slot: usize) -> u64 {
        (0..LAYER_COUNT)
            .filter(|layer| self.plays(*layer, slot))
            .map(|layer| 2 * u64::from(self.runner.step_pulses_for_layer(layer)))
            .max()
            .unwrap_or(0)
    }

    /// Fails when the plain layer holds fewer keys than it has tiles pressed before this step and
    /// lit since: each tile plays a pitch of its own, so a press that sounded nothing, or a note
    /// cut short while its tile stays lit, leaves a key missing.
    pub(super) fn check_plain(&self, step: usize) {
        if self.runner.transport.transport != RuntimeTransportState::Playing {
            return;
        }
        let settled = self
            .armed
            .iter()
            .filter(|armed| armed.is_some_and(|at| at < step))
            .count();
        let held = self.runner.held_keys.held(PLAIN_SLOT as u8);
        assert!(
            held.len() >= settled,
            "step {step}: the plain layer holds {held:?} for {settled} tiles it lit"
        );
    }
}
