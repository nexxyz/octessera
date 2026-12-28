//! The live avenue: a tile a behavior plays at once, or a key on a MIDI keyboard, puts a key down
//! on its layer's Live Inst, and the tile played up, the finger let go or the keyboard's key-up
//! lets it up. A live key plays the layer's Arp, and the Retrig of the Delay Stamp on its tile, as
//! key expression while it is down; it skips the events' targets, Trigger Prob and the stamp's
//! Delay, a closed trigger gate included, so it never waits. Its Retrig splits the rest of the
//! layer's step after the press into even hits, while the transport plays; with the Arp on each
//! hit keeps the key in its pool for the Arp Gate of the time to the next one. Its key-up drops
//! the copies still to come and lets the key go from its Arp pool. A key on no tile plays no
//! copies. A tile also keeps the layer's pitch mapping, Play Transpose, velocity and modulation;
//! a keyboard key plays its own note and velocity.

use super::held_keys::{KeyEvent, KeyPress, Spares};
use super::instrument_runtime::trigger_target;
use super::link_step_span::StepSpan;
use super::modulation::{route_tile_events, RoutedMusicalEvents};
use super::{ArpMode, NativeLayer, NativeLinkLayer, NativeRunner, GRID_WIDTH, INSTRUMENT_COUNT};
use crate::timing_units::LinkDelay;
use platform_core::{
    map_intents_to_musical_events, TileTriggerIntent, TileTriggerKind, TriggerAction,
};

/// What holds a live key down: a tile, or a note of a MIDI keyboard.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum LiveFinger {
    Tile(u8),
    Note(u8),
}

/// A live key down: the layer and finger that pressed it, and the releases that let it up.
#[derive(Clone, Debug)]
pub(super) struct LiveKey {
    pub(super) layer: usize,
    finger: LiveFinger,
    releases: Vec<KeyEvent>,
    /// The keys its press played, as (slot, pitch, pad voice), for the fuzz.
    #[cfg(test)]
    sounded: Vec<(u8, u8, Option<u8>)>,
}

impl LiveKey {
    /// Whether this key holds `slot`'s key `pitch` on `pad_voice`, as its releases would let it up.
    pub(super) fn holds(&self, slot: u8, pitch: u8, pad_voice: Option<u8>) -> bool {
        self.releases.iter().any(|release| {
            matches!(release, KeyEvent::Release { slot: s, pitch: p, pad_voice: released, .. }
                if (*s, *p) == (slot, pitch) && released.is_none_or(|released| pad_voice == Some(released)))
        })
    }
}

/// Whether one of `live_keys` pressed the key `press` puts into the Arp pool of `layer`.
pub(super) fn hold_arp_key(live_keys: &[LiveKey], layer: usize, press: &KeyPress) -> bool {
    let mut held = live_keys.iter().filter(|key| key.layer == layer);
    held.any(|key| press.finger() == Some(key.finger))
}

/// Whether a live key keeps this key down itself: on an Arp layer it only strikes turns.
pub(super) fn held_without_arp(
    live_keys: &[LiveKey],
    layers: &[NativeLayer],
    slot: u8,
    pitch: u8,
    pad_voice: Option<u8>,
) -> bool {
    live_keys.iter().any(|key| {
        layers[key.layer].link.arp.mode == ArpMode::None && key.holds(slot, pitch, pad_voice)
    })
}

impl NativeLinkLayer {
    /// The instrument the layer's live presses play: its Live Inst, unless that is none.
    pub(super) fn live_target(&self) -> Option<usize> {
        (self.live_slot < INSTRUMENT_COUNT).then_some(self.live_slot)
    }
}

impl NativeRunner {
    /// Plays `layer_index`'s live tiles in order: an `Activate` puts its tile's key down, its
    /// Retrig splitting `span`, the rest of the step from a press or a step's own span from that
    /// step; a `Deactivate` lets it up. Also returns the events the presses started a note with,
    /// as their mapping made them, for runtime modulation.
    pub(super) fn play_live_tiles(
        &mut self,
        layer_index: usize,
        tiles: &[TileTriggerIntent],
        span: Option<StepSpan>,
    ) -> (RoutedMusicalEvents, Vec<TileTriggerIntent>) {
        let mut out = RoutedMusicalEvents::default();
        let mut started = Vec::new();
        for intent in tiles {
            let finger = LiveFinger::Tile((intent.y * GRID_WIDTH + intent.x) as u8);
            out.extend(self.let_up_live_key(layer_index, finger));
            if intent.kind == TileTriggerKind::Activate {
                let engine = &self.layers[layer_index].engine;
                let intent = engine.with_mapping_tile(intent.clone());
                let (down, starts) = self.put_live_tile_down(layer_index, finger, &intent, span);
                out.extend(down);
                started.extend(starts);
            }
        }
        (out, started)
    }

    /// Lets up the live keys tile `x`, `y` holds on `layers`, the layers that took its press, as
    /// its finger lets go; their releases go out with the next messages.
    pub(super) fn let_up_live_tile(&mut self, x: usize, y: usize, layers: &[usize]) {
        let finger = LiveFinger::Tile((y * GRID_WIDTH + x) as u8);
        let mut released = RoutedMusicalEvents::default();
        for layer_index in layers {
            released.extend(self.let_up_live_key(*layer_index, finger));
        }
        self.sound_keys(&mut released);
        self.pending_note_offs.extend(released);
    }

    /// Lets up every live key of `layer_index`, a finger's or a keyboard's, as its Live Inst
    /// changing does: their releases go out with the next messages, and a later finger-up or
    /// key-up ends nothing.
    pub(super) fn let_up_layer_live_keys(&mut self, layer_index: usize) {
        let fingers = self
            .live_keys
            .iter()
            .filter(|key| key.layer == layer_index)
            .map(|key| key.finger)
            .collect::<Vec<_>>();
        let mut released = RoutedMusicalEvents::default();
        for finger in fingers {
            released.extend(self.let_up_live_key(layer_index, finger));
        }
        self.forget_keyboard_notes(Some(layer_index), 0);
        self.sound_keys(&mut released);
        self.pending_note_offs.extend(released);
        self.release_left_thru_controls();
    }

    /// Forgets `layer_index`'s live keys and every other layer's on a slot in the `slots` bit
    /// mask, as a drain that released their sound does, so a late finger-up ends nothing struck
    /// since.
    /// Another layer's key forgotten also drops its Retrig copies still waiting in its queue and
    /// leaves that layer's Arp pool, as its finger-up would have.
    pub(super) fn forget_live_keys(&mut self, layer_index: usize, slots: u16, spares: Spares) {
        let (forgotten, kept) = std::mem::take(&mut self.live_keys)
            .into_iter()
            .partition::<Vec<_>, _>(|key| {
                let spared_from = match key.finger {
                    LiveFinger::Note(_) => Spares::Keyboard,
                    LiveFinger::Tile(_) => Spares::Live,
                };
                spares < spared_from
                    && (key.layer == layer_index
                        || key.releases.iter().any(|release| {
                            matches!(release, KeyEvent::Release { slot, .. } if slots >> slot & 1 == 1)
                        }))
            });
        self.live_keys = kept;
        for key in forgotten.iter().filter(|key| key.layer != layer_index) {
            if let Some(queue) = self.delayed_link_events.get_mut(key.layer) {
                queue.retain(|entry| entry.live_finger != Some(key.finger));
            }
            self.let_go_of_arp_keys(key.layer, &key.releases);
        }
    }

    /// Moves the releases of `layer_index`'s live tile keys to the keys `renamed` gives, as a
    /// pitch move moved those keys in its Arp pools, so a finger-up still lets them go.
    pub(super) fn repitch_live_tile_keys(
        &mut self,
        layer_index: usize,
        renamed: impl Fn(u8, usize, u8, Option<u8>) -> Option<(u8, Option<u8>)>,
    ) {
        let engine = &self.layers[layer_index].engine;
        for key in self.live_keys.iter_mut() {
            let LiveFinger::Tile(tile) = key.finger else {
                continue;
            };
            if key.layer != layer_index {
                continue;
            }
            let tile = engine.mapping_tile_index(usize::from(tile));
            for release in &mut key.releases {
                if let KeyEvent::Release {
                    slot,
                    pitch,
                    pad_voice,
                    ..
                } = release
                {
                    if let Some((to, to_voice)) = renamed(*slot, tile, *pitch, *pad_voice) {
                        *pitch = to;
                        *pad_voice = pad_voice.and(to_voice);
                    }
                }
            }
            #[cfg(test)]
            for (slot, pitch, pad_voice) in &mut key.sounded {
                if let Some(to) = renamed(*slot, tile, *pitch, *pad_voice) {
                    (*pitch, *pad_voice) = to;
                }
            }
        }
    }

    fn put_live_tile_down(
        &mut self,
        layer_index: usize,
        finger: LiveFinger,
        intent: &TileTriggerIntent,
        span: Option<StepSpan>,
    ) -> (RoutedMusicalEvents, Vec<TileTriggerIntent>) {
        let Some(slot) = self
            .layers
            .get(layer_index)
            .and_then(|layer| layer.link.live_target())
        else {
            return Default::default();
        };
        let up = TileTriggerIntent {
            kind: TileTriggerKind::Deactivate,
            ..intent.clone()
        };
        let mut mapping = self.layers[layer_index].engine.mapping_config().clone();
        mapping.activate = trigger_target(slot, TriggerAction::NoteOn);
        mapping.deactivate = trigger_target(slot, TriggerAction::NoteOff);
        let transpose_offset = self.play_transpose_offset_for_layer(layer_index);
        let route = |intent: TileTriggerIntent| {
            let mapped = map_intents_to_musical_events(&[intent], &mapping);
            let routed = route_tile_events(
                mapped.events,
                &mapped.event_intents,
                0,
                &self.instruments,
                self.layers.get(layer_index).map(|layer| &layer.link),
                transpose_offset,
            );
            let routed = super::held_keys::tag_layer(routed, layer_index);
            (routed, mapped.intents)
        };
        // A finger whose mapping starts no note, as at intensity 0, holds no key: it plays the
        // tile's note-off, which as a step's drops the tile's waiting copies and its Arp key.
        let (mut down, started) = route(intent.clone());
        for event in &mut down.keys {
            if let KeyEvent::Press(press) = event {
                press.live = true;
                if let Some(source) = &mut press.lane_source {
                    source.finger = Some(finger);
                }
            }
        }
        if started.is_empty() {
            self.start_link_routing();
            let arp = self.layers[layer_index].link.arp.mode != ArpMode::None;
            self.drop_released_tiles(layer_index, &down.keys, arp);
            return (
                self.play_through_arp(layer_index, down, self.arp_now()),
                started,
            );
        }
        let releases = route(up)
            .0
            .keys
            .into_iter()
            .filter(|event| matches!(event, KeyEvent::Release { .. }))
            .collect();
        let stamp = self
            .layers
            .get(layer_index)
            .map_or(0, |layer| layer.link.tile_delay_stamp(intent.x, intent.y));
        let played = self.hold_live_key(layer_index, (finger, stamp), down, releases, span);
        (played, started)
    }

    /// Holds a live key down: `down` plays now through the layer's Arp, its Retrig copies by Delay
    /// Stamp `stamp` (0 for none) split `span`, and `releases` let it up.
    pub(super) fn hold_live_key(
        &mut self,
        layer_index: usize,
        (finger, stamp): (LiveFinger, u8),
        mut down: RoutedMusicalEvents,
        mut releases: Vec<KeyEvent>,
        span: Option<StepSpan>,
    ) -> RoutedMusicalEvents {
        for release in &mut releases {
            if let KeyEvent::Release { finger: held, .. } = release {
                *held = Some(finger);
            }
        }
        let retrigger_count = self
            .layers
            .get(layer_index)
            .map_or(0, |layer| layer.link.stamp_timing(stamp).retrigger_count);
        if let Some(span) = span.filter(|span| self.span_fits_later_hits(*span)) {
            let mut copies = span.hits(LinkDelay::default(), retrigger_count).peekable();
            let mut last = None;
            while let Some(due) = copies.next_if(|due| self.sounds_at_once(layer_index, span, *due))
            {
                last = Some(due);
            }
            if copies.peek().is_some() {
                let sense = self.layers.get(layer_index).map(|layer| &layer.link);
                let timing = super::delay_stamps::DelayStamp {
                    delay: LinkDelay::default(),
                    retrigger_count,
                };
                super::link_routing::mark_arp_gaps(&mut down, sense, span, timing, last);
            }
            self.queue_link_events(layer_index, copies, &down, Some(finger));
        }
        #[cfg(test)]
        let sounded = down
            .presses()
            .map(|press| (press.slot, press.pitch, press.sound.pad_voice()))
            .collect();
        self.live_keys.push(LiveKey {
            layer: layer_index,
            finger,
            releases,
            #[cfg(test)]
            sounded,
        });
        self.play_through_arp(layer_index, down, self.arp_now())
    }

    /// Lets up `layer_index`'s live key `finger` holds, if it is down: its Retrig copies still
    /// to come go, and its releases play through the layer's Arp, which lets the key go.
    pub(super) fn let_up_live_key(
        &mut self,
        layer_index: usize,
        finger: LiveFinger,
    ) -> RoutedMusicalEvents {
        let mut releases = Vec::new();
        let mut was_down = false;
        self.live_keys.retain(|key| {
            if (key.layer, key.finger) != (layer_index, finger) {
                return true;
            }
            was_down = true;
            releases.extend(key.releases.iter().cloned());
            false
        });
        if !was_down {
            return RoutedMusicalEvents::default();
        }
        if let Some(queue) = self.delayed_link_events.get_mut(layer_index) {
            queue.retain(|entry| entry.live_finger != Some(finger));
        }
        let released = RoutedMusicalEvents {
            keys: releases,
            ..RoutedMusicalEvents::default()
        };
        self.play_through_arp(layer_index, released, self.arp_now())
    }

    /// Whether `finger`'s live key on `layer_index` pressed `slot`'s key `pitch` on `pad_voice` when it went down.
    #[cfg(test)]
    pub(super) fn live_key_sounded(
        &self,
        (layer_index, finger): (usize, LiveFinger),
        slot: u8,
        pitch: u8,
        pad_voice: Option<u8>,
    ) -> bool {
        self.live_keys.iter().any(|key| {
            (key.layer, key.finger) == (layer_index, finger)
                && key.sounded.iter().any(|(s, p, on)| {
                    (*s, *p) == (slot, pitch)
                        && pad_voice.is_none_or(|pad_voice| *on == Some(pad_voice))
                })
        })
    }

    /// The live keys down, as their layer and the releases that let them up.
    #[cfg(test)]
    pub(super) fn live_key_releases(&self) -> impl Iterator<Item = (usize, &[KeyEvent])> {
        self.live_keys
            .iter()
            .map(|key| (key.layer, key.releases.as_slice()))
    }

    /// The live keys down, as their layer and the finger that holds them.
    #[cfg(test)]
    pub(super) fn live_key_fingers(&self) -> impl Iterator<Item = (usize, LiveFinger)> + '_ {
        self.live_keys.iter().map(|key| (key.layer, key.finger))
    }

    /// Keeps of every Arp pool only the keys a live key of its layer holds, as Play from Stopped
    /// keeps the live keys down.
    pub(super) fn keep_live_arp_keys(&mut self) {
        let live_keys = std::mem::take(&mut self.live_keys);
        self.keep_arp_keys(|layer, press| hold_arp_key(&live_keys, layer, press));
        self.live_keys = live_keys;
    }
}
