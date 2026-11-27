//! What must hold while the fuzz plays: every held key has something behind it that can still
//! end it, every settled tile of a Keys layer alone on its Hold instrument holds its key, and the
//! plain layer holds exactly the keys of its lit tiles.

use super::super::*;
use super::setup::{KEYS_LAYERS, PLAIN, PLAIN_SLOT};
use super::Run;
use crate::native_runner::held_keys::{KeyEvent, Sound};
use platform_core::{TileTriggerIntent, TileTriggerKind};
use std::collections::BTreeSet;

impl Run {
    /// Fails once a held key has had nothing behind it for longer than its slot's grace. A key
    /// is backed by its own tile lit on a layer whose rows play its slot, or on a scan by its lane
    /// under the bar lit or, on Keys, a finger down in its lane; by a queued release that names
    /// it; by its Notes In key still down; or by an Arp key. Runs every 1/16 step, through the
    /// dark ending, and before anything that drains, so a drain cannot hide a hung key for long.
    pub(super) fn check_keys(&mut self, at: &str) {
        if self.pulses.is_multiple_of(u64::from(super::STEP)) {
            let remembered = self.remembered_voices();
            self.sinks.forget_one_shots(&remembered);
        }
        let mut still = BTreeSet::new();
        for slot in 0..INSTRUMENT_COUNT as u8 {
            for (pitch, sound, holds, origin) in self.runner.held_keys.keys_of(slot) {
                if !holds {
                    continue;
                }
                let key = (slot, pitch, sound.pad());
                if self.backs(key, origin) {
                    continue;
                }
                still.insert(key);
                let since = *self.unbacked.entry(key).or_insert(self.pulses);
                let grace = self.grace_pulses(usize::from(slot));
                assert!(
                    self.pulses - since <= grace,
                    "{at}: slot {slot} holds pitch {pitch} as {sound:?} from {origin:?} with nothing behind it for \
                     {} pulses, more than its grace of {grace}",
                    self.pulses - since,
                );
            }
        }
        self.unbacked.retain(|key, _| still.contains(key));
    }

    /// The voices every remembered key sounds, as the sinks name them.
    fn remembered_voices(&self) -> BTreeSet<String> {
        (0..INSTRUMENT_COUNT as u8)
            .flat_map(|slot| self.runner.held_keys.keys_of(slot))
            .map(|(_, sound, ..)| match sound {
                Sound::Audio { channel, note, .. } => format!("a{channel}.{note}"),
                Sound::Midi { channel, note, .. } => format!("m{channel}.{note}"),
                Sound::Drum(hit) | Sound::Sample(hit) => {
                    format!("t{}.{}.{}", hit.instrument_slot, hit.voice, hit.tile)
                }
            })
            .collect()
    }

    fn plays(&self, layer: usize, slot: usize) -> bool {
        let link = &self.runner.layers[layer].link;
        [link.activate_slot, link.stable_slot, link.deactivate_slot].contains(&slot)
    }

    fn backs(&self, (slot, pitch, pad): (u8, u8, Option<u8>), origin: Option<u8>) -> bool {
        let runner = &self.runner;
        let names = |event: &KeyEvent| match event {
            KeyEvent::Release {
                slot: released,
                pitch: note,
                pad: on,
                ..
            } => (*released, *note) == (slot, pitch) && on.is_none_or(|on| Some(on) == pad),
            KeyEvent::ReleaseAll { slots } => slots & (1 << slot) != 0,
            _ => false,
        };
        let queued = runner
            .delayed_link_events
            .iter()
            .flatten()
            .flat_map(|entry| &entry.events.keys)
            .any(names);
        let arp = runner
            .link_arp
            .keys
            .iter()
            .flatten()
            .any(|press| (press.slot, press.pitch, press.sound.pad()) == (slot, pitch, pad));
        let keyboard = origin.is_none() && runner.keyboard_keys().contains(&(slot, pitch));
        let layers = || (0..LAYER_COUNT).filter(|layer| self.plays(*layer, usize::from(slot)));
        let tile = origin
            .is_some_and(|origin| layers().any(|layer| self.lights(layer, usize::from(origin))));
        queued
            || arp
            || keyboard
            || tile
            || layers().any(|layer| self.names(layer, slot, pitch, pad))
    }

    /// Whether `layer`, playing directly, has a lit tile whose release names the key: its pitch on
    /// the same pad. A key two tiles share ends at the first tile's release, whichever struck it
    /// last.
    fn names(&self, layer: usize, slot: u8, pitch: u8, pad: Option<u8>) -> bool {
        let engine = &self.runner.layers[layer].engine;
        if engine.interpretation_profile().scans() {
            return false;
        }
        let pads = self.runner.tile_pads(usize::from(slot));
        let tiles = engine.model().unwrap().tiles;
        (0..tiles.len()).any(|tile| {
            tiles[tile] && pads[tile] == pad && self.pitch_of(layer, tile) == Some(pitch)
        })
    }

    /// Whether `layer` still has `origin` lit: its tile, or on a scan its lane under the bar or,
    /// on Keys, a finger down anywhere in that lane.
    fn lights(&self, layer: usize, origin: usize) -> bool {
        let engine = &self.runner.layers[layer].engine;
        let tiles = engine.model().unwrap().tiles;
        if !engine.interpretation_profile().scans() {
            return tiles.get(origin) == Some(&true);
        }
        if engine
            .shown_scan_line()
            .nth(origin)
            .is_some_and(|tile| tiles[tile])
        {
            return true;
        }
        let strategy = &engine.interpretation_profile().state.tick;
        engine.behavior() == NativeBehavior::Keys
            && (0..tiles.len()).any(|tile| {
                let (x, y) = (tile % GRID_WIDTH, tile / GRID_WIDTH);
                tiles[tile]
                    && platform_core::scan_bar_position(GRID_WIDTH, GRID_HEIGHT, x, y, strategy)
                        == origin
            })
    }

    /// How long a held key may go unbacked: until the next step of the slowest layer playing its
    /// slot, at its Step Rate or Scan Unit, takes its tile's release or a scan's Off, and one more
    /// such step, plus a check's spacing. A Delay or Retrig adds nothing, since a queued release
    /// backs its key until it lands. The key does not record which layer pressed it, so the
    /// slowest layer on the slot sets the grace.
    fn grace_pulses(&self, slot: usize) -> u64 {
        let step = (0..LAYER_COUNT)
            .filter(|layer| self.plays(*layer, slot))
            .map(|layer| u64::from(self.runner.step_pulses_for_layer(layer)))
            .max()
            .unwrap_or(12);
        2 * step + super::CHECK_PULSES
    }

    /// The pitch `layer`'s tile `index` plays under its Link now, before Play Transpose.
    pub(super) fn pitch_of(&self, layer: usize, index: usize) -> Option<u8> {
        let (x, y) = (index % GRID_WIDTH, index / GRID_WIDTH);
        let profile = self.runner.interpretation_profile_for_layer(layer);
        let degree = platform_core::compute_degree(GRID_WIDTH, GRID_HEIGHT, x, y, &profile);
        let intent = TileTriggerIntent {
            x,
            y,
            degree,
            kind: TileTriggerKind::Activate,
        };
        let mapping = self.runner.mapping_config_for_layer(layer);
        let mapped = platform_core::map_intents_to_musical_events(&[intent], &mapping);
        mapped.events.iter().find_map(|event| match event {
            MusicalEvent::NoteOn { note, .. } => Some(*note),
            _ => None,
        })
    }

    /// The tiles of `layer` pressed at least `settle` steps before `step` and lit since.
    fn settled(&self, layer: usize, step: usize, settle: usize) -> Vec<usize> {
        (0..GRID_WIDTH * GRID_HEIGHT)
            .filter(|index| {
                self.armed[layer][*index].is_some_and(|armed| armed + settle <= step)
                    && self.lit[layer][*index]
            })
            .collect()
    }

    /// After a step: every settled tile of a Keys layer that plays a padless Hold instrument
    /// alone, plainly, holds its pitch; and the plain layer holds exactly the pitches of its
    /// settled tiles, and of its other lit tiles and those let go this step or still waiting for
    /// their Off, nothing else.
    pub(super) fn check_settled(&self, step: usize) {
        if self.runner.transport.transport != RuntimeTransportState::Playing {
            return;
        }
        for layer in (0..KEYS_LAYERS).filter(|layer| *layer != PLAIN) {
            let Some(slot) = self.plays_alone(layer) else {
                continue;
            };
            let held = self.runner.held_keys.held(slot as u8);
            let delay = usize::from(self.runner.layers[layer].link.activate_timing.delay_steps);
            let step_pulses = self.runner.step_pulses_for_layer(layer) as usize;
            let settle = 1 + (step_pulses * (delay + 1)).div_ceil(STEP_PULSES);
            for index in self.settled(layer, step, settle) {
                let pitch = self.pitch_of(layer, index);
                assert!(
                    pitch.is_some_and(|pitch| held.contains(&pitch)),
                    "step {step}: layer {layer}'s settled tile {index} plays {pitch:?}, but slot \
                     {slot} holds {held:?}"
                );
            }
        }
        let held = self
            .runner
            .held_keys
            .held(PLAIN_SLOT as u8)
            .into_iter()
            .collect::<BTreeSet<_>>();
        let pitches = |tiles: Vec<usize>| {
            tiles
                .into_iter()
                .filter_map(|index| self.pitch_of(PLAIN, index))
                .collect::<BTreeSet<_>>()
        };
        let expected = pitches(self.settled(PLAIN, step, 1));
        let lit_or_let_go = (0..GRID_WIDTH * GRID_HEIGHT)
            .filter(|index| self.lit[PLAIN][*index] || self.released[*index] == Some(step))
            .collect::<Vec<_>>();
        let mut allowed = pitches(lit_or_let_go);
        allowed.extend(
            self.runner
                .delayed_link_events
                .iter()
                .flatten()
                .flat_map(|entry| &entry.events.keys)
                .filter_map(|event| match event {
                    KeyEvent::Release { slot, pitch, .. } if usize::from(*slot) == PLAIN_SLOT => {
                        Some(*pitch)
                    }
                    _ => None,
                }),
        );
        assert!(
            expected.is_subset(&held) && held.is_subset(&allowed),
            "step {step}: the plain layer holds {held:?} for settled pitches {expected:?} \
             within {allowed:?}"
        );
    }

    /// The slot `layer` plays alone as a plain Keys layer: every row on one padless Hold
    /// instrument, On and Off only, every tile firing, no scan, Arp or X binding, no other layer
    /// or Notes In key on the slot, and unmuted.
    fn plays_alone(&self, layer: usize) -> Option<usize> {
        let runner = &self.runner;
        let link = &runner.layers[layer].link;
        let slot = link.activate_slot;
        let instrument = runner.instruments.get(slot)?;
        let plain = runner.layers[layer].engine.behavior() == NativeBehavior::Keys
            && [link.stable_slot, link.deactivate_slot] == [slot, slot]
            && (
                link.activate_action,
                link.stable_action,
                link.deactivate_action,
            ) == (
                TriggerAction::NoteOn,
                TriggerAction::None,
                TriggerAction::NoteOff,
            )
            && link.scan_mode == ScanMode::None
            && link.arp.mode == ArpMode::None
            && link.trigger_probability_mode == TriggerProbabilityMode::Full
            && runner.layers[layer]
                .param_mods
                .x
                .iter()
                .all(Option::is_none)
            && runner.layers[layer]
                .param_mods
                .y
                .iter()
                .all(Option::is_none);
        let padless_hold = matches!(
            instrument.kind,
            InstrumentType::Synth | InstrumentType::Fm | InstrumentType::Pluck
        ) && instrument.note_behavior == NoteBehavior::Hold;
        let alone = (0..LAYER_COUNT).all(|other| other == layer || !self.plays(other, slot))
            && !runner
                .keyboard_keys()
                .iter()
                .any(|(channel, _)| usize::from(*channel) == slot);
        (plain && padless_hold && alone && !runner.instrument_muted(slot)).then_some(slot)
    }

    /// Whether `slot` holds a key sounded under another Play Transpose than `layer`'s now: a new
    /// key can then share its voice, and the old key's release ends both.
    pub(super) fn transposed_otherwise(&self, layer: usize, slot: usize) -> bool {
        let offset = i16::from(self.runner.play_transpose_offset_for_layer(layer));
        self.runner.held_keys.keys_of(slot as u8).into_iter().any(
            |(pitch, sound, ..)| match sound {
                Sound::Audio { note, .. } | Sound::Midi { note, .. } => {
                    i16::from(note) - i16::from(pitch) != offset
                }
                Sound::Drum(_) | Sound::Sample(_) => false,
            },
        )
    }
}

const STEP_PULSES: usize = super::STEP as usize;
