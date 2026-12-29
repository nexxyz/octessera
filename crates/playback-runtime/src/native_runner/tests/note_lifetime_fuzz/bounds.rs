//! What every held key needs while the fuzz plays: something behind it that can still end it.

use super::super::*;
use super::setup::{KEYS_LAYERS, LOOPER};
use super::{remembered_voices, Pitches, Run, CHECK_PULSES, TILES};
use crate::native_runner::key_sound::released_voice;
use crate::native_runner::link_events::{LinkEvent, LinkRelease};
use crate::native_runner::live_keys::LiveFinger;
use platform_core::{TileTriggerIntent, TileTriggerKind};
use std::collections::BTreeSet;

/// What a held key's origin layer shows at one check; on a Keys layer only the tiles the script
/// holds, since one it let go stays lit only up to the next step.
pub(super) struct Shown {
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
    /// names it; by a queued release that names it; by its Notes In key or a live key down that
    /// holds it, whose key-up ends it, and a live key left down fails the dark ending; or by its
    /// own layer's Off not reaching it, which leaves it sounding by design until the drain that
    /// puts the Off back. Each key in an Arp pool needs the same behind it. Runs every 1/16 step
    /// and, `strict`, just before anything that drains, where a key unbacked for more than one
    /// step of its own layer already counts as hung, so a drain cannot hide it.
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
        engine_link_setup::assert_engines_follow(&self.runner, at);
        let shown = (0..LAYER_COUNT)
            .map(|layer| self.shown(layer))
            .collect::<Vec<_>>();
        let keyboard = self.runner.keyboard_sounds();
        let mut still = BTreeSet::new();
        for slot in 0..INSTRUMENT_COUNT as u8 {
            for (pitch, sound, holds, origin, pressed, live) in self.runner.held_keys.keys_of(slot)
            {
                if !holds {
                    continue;
                }
                let key = (slot, pitch, sound.pad_voice());
                if self.backs(key, origin, live, &shown, &keyboard) {
                    continue;
                }
                still.insert(key);
                // Each strike of a Looper's recorded press, or of a Keys tap that waited for its
                // step, brings its own end at a later step: it backs the key afresh.
                let pulses = self.pulses;
                let taps = origin
                    .0
                    .is_some_and(|layer| layer == LOOPER || shown[layer].keys);
                let (since, _) = *self
                    .unbacked
                    .entry(key)
                    .and_modify(|entry| {
                        if taps && entry.1 != pressed {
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
        self.check_live_keys_pooled(at);
        self.check_live_keys_held(at);
    }

    /// Every live key down has something the script holds down behind it: a lit tile of its
    /// Keys layer, a finger on the real grid input, the Looper's held finger, or a keyboard key.
    fn check_live_keys_held(&self, at: &str) {
        for (layer, finger) in self.runner.live_key_fingers() {
            let held = match finger {
                LiveFinger::Tile(tile) => {
                    let tile = usize::from(tile);
                    layer < KEYS_LAYERS && self.lit[layer][tile]
                        || self.fingers.get(&tile) == Some(&layer)
                        || layer == LOOPER
                            && self
                                .looper_held
                                .is_some_and(|(x, y)| y * GRID_WIDTH + x == tile)
                }
                LiveFinger::Note(note) => self.keyboard.contains(&(layer as u8, note)),
            };
            assert!(
                held,
                "{at}: layer {layer}'s live key {finger:?} has nothing held behind it"
            );
        }
    }

    pub(super) fn shown(&self, layer: usize) -> Shown {
        let engine = &self.runner.layers[layer].engine;
        let keys = engine.behavior() == NativeBehavior::Keys;
        let mut tiles: [bool; TILES] = engine.model().unwrap().tiles.try_into().unwrap();
        if keys && layer < KEYS_LAYERS {
            for (index, tile) in tiles.iter_mut().enumerate() {
                *tile &= self.lit[layer][index] || self.fingers.get(&index) == Some(&layer);
            }
        }
        Shown {
            tiles,
            scans: engine.interpretation_profile().scans(),
            line: engine.playing_scan_line().collect(),
            keys,
            poly: self.runner.layers[layer].link.scan_lanes == ScanLanes::Poly,
            strategy: engine.interpretation_profile().state.tick.clone(),
        }
    }

    pub(super) fn plays(&self, layer: usize, slot: usize) -> bool {
        let link = &self.runner.layers[layer].link;
        [
            link.activate.slot,
            link.stable.slot,
            link.deactivate.slot,
            link.live_slot,
        ]
        .contains(&slot)
    }

    pub(super) fn backs(
        &self,
        (slot, pitch, pad_voice): (u8, u8, Option<u8>),
        (layer, origin): (Option<usize>, Option<u8>),
        pressed_live: bool,
        shown: &[Shown],
        keyboard: &[(u8, u8)],
    ) -> bool {
        let runner = &self.runner;
        let names = |event: &LinkEvent| match event {
            LinkEvent::Release(LinkRelease { key, .. }) => {
                (key.slot, key.note) == (slot, pitch)
                    && released_voice(&runner.instruments, key)
                        .flatten()
                        .is_none_or(|voice| Some(voice) == pad_voice)
            }
            _ => false,
        };
        let queued = runner
            .delayed_link_events
            .iter()
            .flatten()
            .flat_map(|entry| &entry.events)
            .any(names);
        let keyboard = layer.is_none() && keyboard.contains(&(slot, pitch));
        let live = runner
            .live_keys
            .iter()
            .any(|key| key.holds(&runner.instruments, (slot, pitch, pad_voice)));
        // An Off row sent elsewhere leaves a layer's own notes sounding by design, but a key
        // pressed live ends at its finger-up whatever that row plays.
        let off_left = !live
            && !pressed_live
            && layer.is_some_and(|layer| !self.offs_reach(layer, usize::from(slot)));
        let own = match (layer, origin) {
            (Some(layer), Some(origin)) => {
                self.plays(layer, usize::from(slot))
                    && self.lights(layer, usize::from(origin), pitch, &shown[layer])
            }
            _ => false,
        };
        let pads = || runner.pad_voices(usize::from(slot));
        let named = (0..LAYER_COUNT)
            .filter(|layer| self.plays(*layer, usize::from(slot)) && !shown[*layer].scans)
            .any(|layer| {
                let pads = pads();
                (0..TILES).any(|tile| {
                    shown[layer].tiles[tile]
                        && pads[tile] == pad_voice
                        && self.pitch_of(layer, tile) == Some(pitch)
                })
            });
        queued || keyboard || live || own || named || off_left
    }

    /// Whether `layer`'s Off ends its keys on `slot`: its Off row plays a note-off there and
    /// Always Note Off keeps the dice off it.
    fn offs_reach(&self, layer: usize, slot: usize) -> bool {
        let link = &self.runner.layers[layer].link;
        link.deactivate.action == TriggerAction::NoteOff
            && link.deactivate.slot == slot
            && link.always_note_off
    }

    /// Whether `layer` still has `origin` lit for a key of `pitch`: its tile at that pitch, also
    /// while the tile's intensity maps to 0, since a note it struck before sounds on until it goes
    /// dark; or on a scan its lane under the bar or, on Keys or in poly lanes, a tile lit anywhere
    /// in that lane, whose Off comes as the bar leaves it, within a lap. In poly lanes an Off and an On of
    /// a lane on one step, as at a page turn, leave the key down for that tile.
    fn lights(&self, layer: usize, origin: usize, pitch: u8, shown: &Shown) -> bool {
        if !shown.scans {
            let heard = self.pitch_of(layer, origin);
            return shown.tiles.get(origin) == Some(&true)
                && (heard == Some(pitch)
                    || heard.is_none() && self.pitch_table(layer, false)[origin] == Some(pitch));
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
                    && platform_core::scan_line_position(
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
    /// spacings. On a scan at another speed than its world those are steps of the world, which
    /// lights a quantized tap at one and darkens it at the next, with one of the line to read it
    /// on top. A Delay or Retrig adds nothing, since a queued release backs its key until it
    /// lands. A key no layer pressed takes the slowest layer on its slot. A Looper's key ends at
    /// its recorded release, which may come a whole loop later, and its tile shows only as the
    /// loop plays it, so it has a loop on top.
    pub(super) fn grace_pulses(&self, slot: usize, layer: Option<usize>, strict: bool) -> u64 {
        let of = |layer: usize| {
            let world = u64::from(self.runner.layer_step_rate_pulses(layer));
            let line = u64::from(self.runner.step_pulses_for_layer(layer));
            // Without a scan the notes go by the world's steps, so the two are the same.
            match world == line {
                true => (line, 2 * line),
                false => (world + line, 2 * world + line),
            }
        };
        let (one, two) = match layer {
            Some(LOOPER) => {
                let step = u64::from(self.runner.step_pulses_for_layer(LOOPER));
                let loop_steps = self.runner.layers[LOOPER].behavior_config["lengthSteps"]
                    .as_u64()
                    .unwrap_or(8);
                return step * (loop_steps + 2) + 2 * CHECK_PULSES;
            }
            Some(layer) => of(layer),
            None => (0..LAYER_COUNT)
                .filter(|layer| self.plays(*layer, slot))
                .map(of)
                .max()
                .unwrap_or((12, 24)),
        };
        if strict {
            one + 2 * CHECK_PULSES
        } else {
            two + CHECK_PULSES
        }
    }

    /// Every tile's pitch under `layer`'s Link now, before Play Transpose, whatever its On row
    /// plays: a live press plays it on Live Inst all the same. `heard`, a tile whose intensity the
    /// layer's Intensity takes to 0 has none; else every tile plays at full Intensity.
    pub(super) fn pitch_table(&self, layer: usize, heard: bool) -> Pitches {
        let profile = self.runner.interpretation_profile_for_layer(layer);
        let mut mapping = self.runner.mapping_config_for_layer(layer);
        mapping.activate.action = TriggerAction::NoteOn;
        if !heard {
            mapping.intensity = platform_core::IntensityScale::default();
        }
        let model = self.runner.layers[layer].engine.model().unwrap();
        let intents = (0..TILES)
            .map(|index| {
                let (x, y) = (index % GRID_WIDTH, index / GRID_WIDTH);
                TileTriggerIntent {
                    x,
                    y,
                    degree: platform_core::compute_degree(GRID_WIDTH, GRID_HEIGHT, x, y, &profile),
                    kind: TileTriggerKind::Activate,
                    intensity: model.tile_intensity(x, y),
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
