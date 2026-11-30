//! What every held key needs while the fuzz plays: something behind it that can still end it.

use super::super::*;
use super::setup::LOOPER;
use super::{remembered_voices, Pitches, Run, CHECK_PULSES, TILES};
use crate::native_runner::held_keys::KeyEvent;
use platform_core::{TileTriggerIntent, TileTriggerKind};
use std::collections::BTreeSet;

/// What a held key's origin layer shows at one check.
struct Shown {
    tiles: [bool; TILES],
    scans: bool,
    line: Vec<usize>,
    keys: bool,
    /// Whether it scans in poly lanes.
    poly: bool,
    strategy: platform_core::TickStrategy,
}

impl Run {
    /// Fails once a held key has had nothing behind it for longer than its grace. A key is
    /// backed by its own layer, when that layer still plays its slot: the tile that pressed it
    /// lit at the key's pitch or, on a scan, the key's lane lit under the bar or, on Keys, a
    /// finger down in that lane; by any lit tile of a direct layer on its slot whose release
    /// names it; by a queued release that names it; or by its Notes In key still down. Each key
    /// in an Arp pool needs the same behind it. Runs every 1/16 step and, `strict`, just before anything that drains, where a key
    /// unbacked for more than one step of its own layer already counts as hung, so a drain cannot
    /// hide it.
    pub(super) fn check_keys(&mut self, at: &str, strict: bool) {
        self.forget_pitches();
        self.take_drains();
        self.unsettle_waiting_offs();
        if !self.checks {
            return;
        }
        if self.pulses.is_multiple_of(u64::from(super::STEP)) {
            let remembered = remembered_voices(&self.runner);
            self.sinks.forget_one_shots(&remembered);
        }
        let shown = (0..LAYER_COUNT)
            .map(|layer| self.shown(layer))
            .collect::<Vec<_>>();
        let keyboard = self.runner.keyboard_sounds();
        let mut still = BTreeSet::new();
        for slot in 0..INSTRUMENT_COUNT as u8 {
            for (pitch, sound, holds, origin, pressed) in self.runner.held_keys.keys_of(slot) {
                if !holds {
                    continue;
                }
                let key = (slot, pitch, sound.pad());
                if self.backs(key, origin, &shown, &keyboard) {
                    continue;
                }
                still.insert(key);
                // A Looper plays back its recorded presses and releases, so each strike of its
                // brings its own end at the loop's later step: it backs the key afresh.
                let pulses = self.pulses;
                let looper = origin.0 == Some(LOOPER);
                let (since, _) = *self
                    .unbacked
                    .entry(key)
                    .and_modify(|entry| {
                        if looper && entry.1 != pressed {
                            *entry = (pulses, pressed);
                        }
                    })
                    .or_insert((pulses, pressed));
                let grace = self.grace_pulses(usize::from(slot), origin.0, strict);
                assert!(
                    self.pulses - since <= grace,
                    "{at}: slot {slot} holds pitch {pitch} as {sound:?} from {origin:?} with \
                     nothing behind it for {} pulses, more than its grace of {grace}",
                    self.pulses - since,
                );
            }
        }
        self.unbacked.retain(|key, _| still.contains(key));
        self.check_arp_pools(at, strict, &shown, &keyboard);
    }

    /// Fails once a key in a layer's Arp pool has had nothing down behind it, a lit tile, a
    /// queued release, a finger or a Notes In key, for longer than a held key's grace; a Retrig
    /// hit's key is down for its window.
    fn check_arp_pools(&mut self, at: &str, strict: bool, shown: &[Shown], keyboard: &[(u8, u8)]) {
        let pooled = (0..LAYER_COUNT)
            .flat_map(|layer| {
                self.runner.link_arp.pools[layer]
                    .iter()
                    .flat_map(|pool| &pool.keys)
                    .filter(|key| key.until.is_none())
                    .map(move |key| (layer, key.press.clone()))
            })
            .collect::<Vec<_>>();
        let mut still = BTreeSet::new();
        for (layer, press) in pooled {
            let key = (press.slot, press.pitch, press.sound.pad());
            if self.backs(key, (press.layer, press.origin), shown, keyboard) {
                continue;
            }
            let entry = (layer, key.0, key.1, key.2);
            still.insert(entry);
            let since = *self.unbacked_arp.entry(entry).or_insert(self.pulses);
            let grace = self.grace_pulses(usize::from(press.slot), press.layer, strict);
            assert!(
                self.pulses - since <= grace,
                "{at}: layer {layer}'s Arp pool keeps slot {} pitch {} from {:?} with nothing \
                 down behind it for {} pulses, more than its grace of {grace}",
                key.0,
                key.1,
                (press.layer, press.origin),
                self.pulses - since,
            );
        }
        self.unbacked_arp.retain(|key, _| still.contains(key));
    }

    fn shown(&self, layer: usize) -> Shown {
        let engine = &self.runner.layers[layer].engine;
        Shown {
            tiles: engine.model().unwrap().tiles.try_into().unwrap(),
            scans: engine.interpretation_profile().scans(),
            line: engine.shown_scan_line().collect(),
            keys: engine.behavior() == NativeBehavior::Keys,
            poly: self.runner.layers[layer].link.scan_lanes == ScanLanes::Poly,
            strategy: engine.interpretation_profile().state.tick.clone(),
        }
    }

    pub(super) fn plays(&self, layer: usize, slot: usize) -> bool {
        let link = &self.runner.layers[layer].link;
        [
            link.activate_slot,
            link.stable_slot,
            link.deactivate_slot,
            link.live_slot,
        ]
        .contains(&slot)
    }

    fn backs(
        &self,
        (slot, pitch, pad): (u8, u8, Option<u8>),
        (layer, origin): (Option<usize>, Option<u8>),
        shown: &[Shown],
        keyboard: &[(u8, u8)],
    ) -> bool {
        let runner = &self.runner;
        let names = |event: &KeyEvent| match event {
            KeyEvent::Release {
                slot: released,
                pitch: note,
                pad: on,
                ..
            } => (*released, *note) == (slot, pitch) && on.is_none_or(|on| Some(on) == pad),
            _ => false,
        };
        let queued = runner
            .delayed_link_events
            .iter()
            .flatten()
            .flat_map(|entry| &entry.events.keys)
            .any(names);
        let keyboard = layer.is_none() && keyboard.contains(&(slot, pitch));
        let own = match (layer, origin) {
            (Some(layer), Some(origin)) => {
                self.plays(layer, usize::from(slot))
                    && self.lights(layer, usize::from(origin), pitch, &shown[layer])
            }
            _ => false,
        };
        let pads = || runner.tile_pads(usize::from(slot));
        let named = (0..LAYER_COUNT)
            .filter(|layer| self.plays(*layer, usize::from(slot)) && !shown[*layer].scans)
            .any(|layer| {
                let pads = pads();
                (0..TILES).any(|tile| {
                    shown[layer].tiles[tile]
                        && pads[tile] == pad
                        && self.pitch_of(layer, tile) == Some(pitch)
                })
            });
        queued || keyboard || own || named
    }

    /// Whether `layer` still has `origin` lit for a key of `pitch`: its tile at that pitch, or on
    /// a scan its lane under the bar or, on Keys or in poly lanes, a tile lit anywhere in that
    /// lane, whose Off comes as the bar leaves it, within a lap. In poly lanes an Off and an On of
    /// a lane on one step, as at a page turn, leave the key down for that tile.
    fn lights(&self, layer: usize, origin: usize, pitch: u8, shown: &Shown) -> bool {
        if !shown.scans {
            return shown.tiles.get(origin) == Some(&true)
                && self.pitch_of(layer, origin) == Some(pitch);
        }
        if shown
            .line
            .get(origin)
            .is_some_and(|tile| shown.tiles[*tile])
        {
            return true;
        }
        (shown.keys || shown.poly)
            && (0..TILES).any(|tile| {
                let (x, y) = (tile % GRID_WIDTH, tile / GRID_WIDTH);
                shown.tiles[tile]
                    && platform_core::scan_bar_position(
                        GRID_WIDTH,
                        GRID_HEIGHT,
                        x,
                        y,
                        &shown.strategy,
                    ) == origin
            })
    }

    /// How long a held key may go unbacked: until the next step of its own layer, at its Step
    /// Rate or Scan Unit, takes its tile's release or a scan's Off, and one more such step, plus
    /// a check's spacing; just before a drain, off the checks' grid, only the one step and two
    /// spacings. A Delay or Retrig adds nothing, since a queued release backs its key until it
    /// lands. A key no layer pressed takes the slowest layer on its slot. A Looper's key ends at
    /// its recorded release, which may come a whole loop later, and its tile shows only as the
    /// loop plays it, so it has a loop on top.
    fn grace_pulses(&self, slot: usize, layer: Option<usize>, strict: bool) -> u64 {
        let step = match layer {
            Some(LOOPER) => {
                let step = u64::from(self.runner.step_pulses_for_layer(LOOPER));
                let loop_steps = self.runner.layers[LOOPER].behavior_config["lengthSteps"]
                    .as_u64()
                    .unwrap_or(8);
                return step * (loop_steps + 2) + 2 * CHECK_PULSES;
            }
            Some(layer) => u64::from(self.runner.step_pulses_for_layer(layer)),
            None => (0..LAYER_COUNT)
                .filter(|layer| self.plays(*layer, slot))
                .map(|layer| u64::from(self.runner.step_pulses_for_layer(layer)))
                .max()
                .unwrap_or(12),
        };
        if strict {
            step + 2 * CHECK_PULSES
        } else {
            2 * step + CHECK_PULSES
        }
    }

    /// Every tile's pitch under `layer`'s Link now, before Play Transpose, whatever its On row
    /// plays: a live press plays it on Live Inst all the same.
    pub(super) fn pitch_table(&self, layer: usize) -> Pitches {
        let profile = self.runner.interpretation_profile_for_layer(layer);
        let mut mapping = self.runner.mapping_config_for_layer(layer);
        mapping.activate.action = TriggerAction::NoteOn;
        let intents = (0..TILES)
            .map(|index| {
                let (x, y) = (index % GRID_WIDTH, index / GRID_WIDTH);
                TileTriggerIntent {
                    x,
                    y,
                    degree: platform_core::compute_degree(GRID_WIDTH, GRID_HEIGHT, x, y, &profile),
                    kind: TileTriggerKind::Activate,
                }
            })
            .collect::<Vec<_>>();
        let mapped = platform_core::map_intents_to_musical_events(&intents, &mapping);
        let mut pitches = [None; TILES];
        for (event, intent) in mapped.events.iter().zip(&mapped.event_intents) {
            if let MusicalEvent::NoteOn { note, .. } = event {
                pitches[intent.y * GRID_WIDTH + intent.x] = Some(*note);
            }
        }
        pitches
    }
}
