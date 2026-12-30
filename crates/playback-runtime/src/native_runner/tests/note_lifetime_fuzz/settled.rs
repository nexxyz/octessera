//! Which Keys tiles are settled, and what a settled tile must hold: every settled tile of a Keys
//! layer alone on a padless Hold instrument holds its pitch, and the plain layer holds exactly the
//! pitches of its tiles.

use super::super::*;
use super::setup::{KEYS_LAYERS, PLAIN, PLAIN_SLOT};
use super::{Run, TILES};
use crate::native_runner::held_keys::Sound;
use crate::native_runner::link_events::LinkEvent;
use platform_core::NativeBehaviorState;
use std::collections::BTreeSet;

/// What decides how a Keys layer's tiles sound: its behavior, Link and bindings, and its
/// instrument, mute and Play Transpose.
#[derive(PartialEq)]
pub(super) struct Fingerprint {
    behavior: String,
    link: NativeLinkLayer,
    mods: NativeParamMods,
    instrument: Option<(InstrumentType, NoteBehavior, bool, Option<u8>)>,
    muted: bool,
    transpose: i8,
}

impl Run {
    pub(super) fn fingerprints(&self) -> Vec<Fingerprint> {
        (0..KEYS_LAYERS)
            .map(|index| {
                let layer = &self.runner.layers[index];
                let slot = self.keys_slot(index);
                Fingerprint {
                    behavior: layer.behavior_id.clone(),
                    link: layer.link.clone(),
                    mods: layer.param_mods.clone(),
                    instrument: self.runner.instruments.get(slot).map(|instrument| {
                        (
                            instrument.kind,
                            instrument.note_behavior,
                            instrument.note_off_cuts,
                            instrument.midi_output_channel(),
                        )
                    }),
                    muted: self.runner.instrument_muted(slot),
                    transpose: self.runner.play_transpose_offset_for_layer(index),
                }
            })
            .collect()
    }

    /// Forgets which Keys tiles are settled, after anything that may have ended or moved their
    /// keys; `drain` also forgets the plain layer's.
    pub(super) fn unsettle(&mut self, drain: bool) {
        for layer in (0..KEYS_LAYERS).filter(|layer| drain || *layer != PLAIN) {
            self.armed[layer] = [None; TILES];
        }
    }

    /// Forgets which tiles are settled on the Keys layers whose sound `before` no longer
    /// describes, on those whose instrument a layer drain released, and on those that no longer
    /// play alone.
    pub(super) fn unsettle_changed(&mut self, before: &[Fingerprint]) {
        self.take_drains();
        let now = self.fingerprints();
        for layer in (0..KEYS_LAYERS).filter(|layer| before[*layer] != now[*layer]) {
            self.armed[layer] = [None; TILES];
        }
        self.track_alone();
    }

    /// Forgets which tiles are settled on the Keys layers that do not play alone, since another
    /// source on their instrument may release a key they share; and as a layer comes to play alone
    /// during Play, with every press and release of its tiles landed, settles each of its lit
    /// tiles whose key its instrument holds right then, with no queued release naming it.
    fn track_alone(&mut self) {
        let playing = self.runner.transport.transport == RuntimeTransportState::Playing;
        for layer in (0..KEYS_LAYERS).filter(|layer| *layer != PLAIN) {
            let Some(slot) = self.plays_alone(layer) else {
                self.armed[layer] = [None; TILES];
                self.alone[layer] = false;
                continue;
            };
            // A quantized press or release still on its way may yet end a key the tiles share.
            let shown = self.runner.layers[layer].engine.model().unwrap().tiles;
            if std::mem::replace(&mut self.alone[layer], true)
                || !playing
                || self.transposed_otherwise(layer, slot)
                || shown[..] != self.lit[layer][..]
            {
                continue;
            }
            let held = self.runner.held_keys.held(slot as u8);
            for index in (0..TILES).filter(|index| self.lit[layer][*index]) {
                let pitch = self.pitch_of(layer, index);
                if pitch.is_some_and(|pitch| held.contains(&pitch) && !self.queued(slot, pitch)) {
                    self.armed[layer][index].get_or_insert(0);
                }
            }
        }
    }

    /// Forgets the settled tiles whose pitch a waiting Off on their instrument names: it ends
    /// their note when it lands, as plain events do, and they settle again only once pressed anew.
    pub(super) fn unsettle_waiting_offs(&mut self) {
        for layer in 0..KEYS_LAYERS {
            let slot = self.keys_slot(layer);
            for index in 0..TILES {
                let cut = self.armed[layer][index].is_some()
                    && self
                        .pitch_of(layer, index)
                        .is_some_and(|pitch| self.queued(slot, pitch));
                if cut {
                    self.armed[layer][index] = None;
                }
            }
        }
    }

    /// Forgets the settled tiles whose pitch an Off queued since the last call names, waiting or
    /// landed already: a read of several pulses may queue and land it at once. An Off of a tile
    /// the script still holds lit on an unscanned Keys layer has no let-go tile behind it, so the
    /// tiles it would cut stay settled for the checks to find it.
    pub(super) fn unsettle_queued_offs(&mut self) {
        for (queue, slot, pitch, tile) in std::mem::take(&mut self.runner.test_queued_releases) {
            let held_lit = queue < KEYS_LAYERS
                && self.runner.layers[queue].link.scan_mode == ScanMode::None
                && tile.is_some_and(|tile| self.lit[queue][usize::from(tile)]);
            if held_lit {
                continue;
            }
            for layer in 0..KEYS_LAYERS {
                if self.keys_slot(layer) != usize::from(slot) {
                    continue;
                }
                for index in 0..TILES {
                    if self.pitch_of(layer, index) == Some(pitch) {
                        self.armed[layer][index] = None;
                    }
                }
            }
        }
    }

    /// Whether a queued release names `pitch` on `slot`.
    pub(super) fn queued(&self, slot: usize, pitch: u8) -> bool {
        self.runner
            .delayed_link_events
            .iter()
            .flatten()
            .flat_map(|entry| &entry.events)
            .any(|event| {
                matches!(event, LinkEvent::Release(release)
                    if (usize::from(release.key.slot), release.key.note) == (slot, pitch))
            })
    }

    /// Whether a tile of `pitch` on Keys `layer`, pressed and let go again, still waits for its step.
    pub(super) fn tapped(&self, layer: usize, pitch: u8) -> bool {
        let NativeBehaviorState::Keys(keys) = self.runner.layers[layer].engine.state() else {
            return false;
        };
        let waiting = keys.pressed_tiles.iter().zip(&keys.held_tiles);
        (waiting.enumerate()).any(|(index, (pressed, held))| {
            *pressed && !held && self.pitch_of(layer, index) == Some(pitch)
        })
    }

    /// Forgets which tiles are settled on the Keys layers that play `slot`.
    pub(super) fn unsettle_slot(&mut self, slot: usize) {
        for layer in 0..KEYS_LAYERS {
            if self.keys_slot(layer) == slot {
                self.armed[layer] = [None; TILES];
            }
        }
    }

    /// Takes the layer drains since the last take: each releases the instruments its layer's rows
    /// played before or play now, so the Keys tiles on those instruments are no longer settled. A
    /// drain that releases any other instrument is wrong, and leaves its tiles settled for the
    /// checks to find their keys gone.
    pub(super) fn take_drains(&mut self) {
        let rows = |run: &Run, layer: usize| {
            let link = &run.runner.layers[layer].link;
            [
                link.activate.slot,
                link.stable.slot,
                link.deactivate.slot,
                link.live_slot,
            ]
            .into_iter()
            .filter(|slot| *slot < INSTRUMENT_COUNT)
            .fold(0_u16, |slots, slot| slots | 1 << slot)
        };
        for (layer, slots) in std::mem::take(&mut self.runner.test_layer_drains) {
            let expected = self.rows[layer] | rows(self, layer);
            for slot in (0..INSTRUMENT_COUNT).filter(|slot| slots & expected & 1 << slot != 0) {
                self.unsettle_slot(slot);
            }
        }
        for layer in 0..LAYER_COUNT {
            self.rows[layer] = rows(self, layer);
        }
    }

    /// The tiles of `layer` pressed at least `settle` steps before `step` and lit since, but not
    /// unstamped ones, which play nothing, nor those whose pitch a waiting Off on the layer's
    /// instrument may yet end.
    fn settled(&self, layer: usize, step: usize, settle: usize) -> Vec<usize> {
        let slot = self.keys_slot(layer);
        (0..TILES)
            .filter(|index| {
                self.armed[layer][*index].is_some_and(|armed| armed + settle <= step)
                    && self.lit[layer][*index]
                    && self
                        .pitch_of(layer, *index)
                        .is_some_and(|pitch| !self.queued(slot, pitch))
            })
            .collect()
    }

    /// After a step: every settled tile of a Keys layer that plays a padless Hold instrument
    /// alone, plainly, holds its pitch; and the plain layer holds exactly the pitches of its
    /// settled tiles, and of its other lit tiles and those let go this step or still waiting for
    /// their Off, nothing else.
    pub(super) fn check_settled(&mut self, step: usize) {
        self.forget_pitches();
        self.take_drains();
        self.track_alone();
        if !self.checks || self.runner.transport.transport != RuntimeTransportState::Playing {
            return;
        }
        for layer in (0..KEYS_LAYERS).filter(|layer| *layer != PLAIN) {
            let Some(slot) = self.plays_alone(layer) else {
                continue;
            };
            let held = self.runner.held_keys.held(slot as u8);
            let step_pulses = self.runner.step_pulses_for_layer(layer) as usize;
            let settle = 1 + step_pulses.div_ceil(super::STEP as usize);
            for index in self.settled(layer, step, settle) {
                self.settled_checks[layer] += 1;
                let pitch = self.pitch_of(layer, index);
                assert!(
                    pitch.is_some_and(|pitch| held.contains(&pitch)),
                    "step {step}: layer {layer}'s settled tile {index} plays {pitch:?}, but slot \
                     {slot} holds {held:?}"
                );
            }
        }
        self.check_plain(step);
    }

    /// The plain layer holds exactly the pitches of its settled tiles, and of its other lit tiles
    /// and those let go this step or still waiting for their Off, nothing else: after each fuzz
    /// step and at each step of its own, while its stamps' Delay and Retrig hits land.
    pub(super) fn check_plain(&mut self, step: usize) {
        if !self.checks || self.runner.transport.transport != RuntimeTransportState::Playing {
            return;
        }
        self.forget_pitches();
        self.take_drains();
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
        let lit_or_let_go = (0..TILES)
            .filter(|index| self.lit[PLAIN][*index] || self.released[*index] == Some(step))
            .collect::<Vec<_>>();
        let mut allowed = pitches(lit_or_let_go);
        allowed.extend(
            self.runner
                .delayed_link_events
                .iter()
                .flatten()
                .flat_map(|entry| &entry.events)
                .filter_map(|event| match event {
                    LinkEvent::Release(release) if usize::from(release.key.slot) == PLAIN_SLOT => {
                        Some(release.key.note)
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
    /// instrument, On and Off only, every tile firing, no Retrig on its tiles, whose repeats have a
    /// length, no scan, Arp or X binding, no other layer or Notes In key on the slot, and unmuted.
    pub(super) fn plays_alone(&self, layer: usize) -> Option<usize> {
        let runner = &self.runner;
        let link = &runner.layers[layer].link;
        let slot = self.keys_slot(layer);
        let instrument = runner.instruments.get(slot)?;
        let mods = &runner.layers[layer].param_mods;
        let plain = runner.layers[layer].engine.behavior() == NativeBehavior::Keys
            && [
                link.activate.slot,
                link.stable.slot,
                link.deactivate.slot,
                link.live_slot,
            ] == [slot; 4]
            && (
                link.activate.action,
                link.stable.action,
                link.deactivate.action,
            ) == (
                TriggerAction::NoteOn,
                TriggerAction::None,
                TriggerAction::NoteOff,
            )
            && link
                .delay_stamp_tiles
                .iter()
                .all(|stamp| link.stamp_timing(*stamp).retrigger_count == 0)
            && link.scan_mode == ScanMode::None
            && link.arp.mode == ArpMode::None
            && link.trigger_probability_mode == TriggerProbabilityMode::Full
            && mods.x.iter().chain(&mods.y).all(Option::is_none);
        let padless_hold =
            instrument.kind.is_pitched_voice() && instrument.note_behavior == NoteBehavior::Hold;
        let alone = (0..LAYER_COUNT).all(|other| other == layer || !self.plays(other, slot))
            && !runner
                .keyboard_sounds()
                .iter()
                .any(|(sounding, _)| usize::from(*sounding) == slot);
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
