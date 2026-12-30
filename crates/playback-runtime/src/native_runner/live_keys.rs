//! The live avenue: a tile a behavior plays at once puts a key down on its layer's Tile On
//! instrument while Tile On plays a note, and the tile played up or let go lets it up, whatever
//! holds the tile, a finger, a MIDI keyboard's key or its pedal. A live key plays the layer's Arp,
//! and the Retrig of the Delay Stamp on its tile, as key expression while it is down; it skips
//! Trigger Prob and the stamp's Delay, a closed trigger gate included, so it never waits. Its
//! Retrig splits the rest of the layer's step after the press into even hits, while the transport
//! plays; with the Arp on each hit keeps the key in its pool for the Arp Gate of the time to the
//! next one. Its release drops the copies still to come and lets the key go from its Arp pool. It
//! keeps the layer's pitch mapping, Play Transpose, velocity and modulation.

use super::held_keys::KeyRelease;
use super::instrument_runtime::trigger_target;
#[cfg(test)]
use super::key_sound::lets_up;
use super::link_events::{tag_layer, LinkEvent, LinkPress, LinkRelease};
use super::link_step_span::StepSpan;
use super::modulation::tile_routing::TilePlace;
use super::modulation::{route_tile_events, RoutedMusicalEvents};
use super::native_layer::NativeLayer;
#[cfg(test)]
use super::pad::Pad;
use super::player::Spares;
use super::{
    ArpMode, NativeLinkEvent, NativeLinkLayer, NativeRunner, GRID_WIDTH, INSTRUMENT_COUNT,
};
use crate::timing_units::LinkDelay;
use platform_core::{
    map_intents_to_musical_events, TileTriggerIntent, TileTriggerKind, TriggerAction,
};

/// The tile that holds a live key down, by index.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct LiveTile(pub(super) u8);

impl LiveTile {
    fn at(x: usize, y: usize) -> Self {
        Self((y * GRID_WIDTH + x) as u8)
    }
}

/// A live key down: the layer and tile that pressed it, and the release that lets it up.
#[derive(Clone, Debug)]
pub(super) struct LiveKey {
    pub(super) layer: usize,
    tile: LiveTile,
    release: Option<LinkRelease>,
    /// The keys its press played, as (slot, pitch, pad), for the fuzz.
    #[cfg(test)]
    sounded: Vec<(u8, u8, Pad)>,
}

#[cfg(test)]
impl LiveKey {
    /// Whether this key holds the key of a slot, note and pad voice, as its release would let it up
    /// on `runner` now.
    pub(super) fn holds(&self, runner: &NativeRunner, held: (u8, u8, Option<u8>)) -> bool {
        (self.release).is_some_and(|LinkRelease { key, .. }| {
            !runner.held_keys.has_forgotten(&key) && lets_up(&runner.instruments, &key, held)
        })
    }
}

/// Whether one of `live_keys` pressed the key `press` puts into the Arp pool of `layer`.
pub(super) fn hold_arp_key(live_keys: &[LiveKey], layer: usize, press: &LinkPress) -> bool {
    let mut held = live_keys.iter().filter(|key| key.layer == layer);
    held.any(|key| press.live_tile == Some(key.tile))
}

impl NativeLinkLayer {
    /// The instrument the layer's hands play: Tile On's, while Tile On plays a note.
    pub(super) fn live_target(&self) -> Option<usize> {
        let NativeLinkEvent { slot, action } = self.activate;
        (action == TriggerAction::NoteOn && slot < INSTRUMENT_COUNT).then_some(slot)
    }
}

impl NativeRunner {
    /// Plays `layer_index`'s live tiles in order: an `Activate` puts its tile's key down, its
    /// Retrig splitting `span`, the rest of the step; a `Deactivate` lets it up. Also returns the events the presses started a note with,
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
            let tile = LiveTile::at(intent.x, intent.y);
            out.extend(self.let_up_live_key(layer_index, tile));
            if intent.kind == TileTriggerKind::Activate {
                let engine = &self.layers[layer_index].engine;
                let intent = engine.with_mapping_tile(intent.clone());
                let (down, starts) = self.put_live_tile_down(layer_index, tile, &intent, span);
                out.extend(down);
                started.extend(starts);
            }
        }
        (out, started)
    }

    /// Lets up the live key tile `x`, `y` holds on `layer_index`, as the tile is let go; its
    /// release goes out with the next messages.
    pub(super) fn let_up_live_tile(&mut self, layer_index: usize, x: usize, y: usize) {
        let mut released = self.let_up_live_key(layer_index, LiveTile::at(x, y));
        self.sound_keys(&mut released);
        self.pending_note_offs.extend(released);
    }

    /// Forgets `layer_index`'s live keys and every other layer's on a slot in the `slots` bit
    /// mask, as a drain that released their sound does, so a late release ends nothing struck
    /// since; with `spares` at `Live` none. Another layer's key forgotten also drops its Retrig
    /// copies still waiting in its queue and leaves that layer's Arp pool, as its release would
    /// have.
    pub(super) fn forget_live_keys(&mut self, layer_index: usize, slots: u16, spares: Spares) {
        if spares == Spares::Live {
            return;
        }
        let (forgotten, kept) = std::mem::take(&mut self.live_keys)
            .into_iter()
            .partition::<Vec<_>, _>(|key| {
                key.layer == layer_index
                    || (key.release).is_some_and(|release| slots >> release.key.slot & 1 == 1)
            });
        self.live_keys = kept;
        for key in forgotten.iter().filter(|key| key.layer != layer_index) {
            if let Some(queue) = self.delayed_link_events.get_mut(key.layer) {
                queue.retain(|entry| entry.live_tile != Some(key.tile));
            }
            self.let_go_of_arp_keys(key.layer, key.release.as_slice());
        }
    }

    /// Moves the releases of `layer_index`'s live tile keys to the keys `renamed` gives, as a
    /// pitch move moved those keys in its Arp pools, so letting the tile go still lets them go.
    pub(super) fn repitch_live_tile_keys(
        &mut self,
        layer_index: usize,
        renamed: impl Fn(u8, usize, u8) -> Option<u8>,
    ) {
        let engine = &self.layers[layer_index].engine;
        for key in self.live_keys.iter_mut() {
            if key.layer != layer_index {
                continue;
            }
            let tile = engine.mapping_tile_index(usize::from(key.tile.0));
            if let Some(release) = &mut key.release {
                let key = &mut release.key;
                key.note = renamed(key.slot, tile, key.note).unwrap_or(key.note);
            }
            #[cfg(test)]
            for (slot, pitch, _) in &mut key.sounded {
                *pitch = renamed(*slot, tile, *pitch).unwrap_or(*pitch);
            }
        }
    }

    fn put_live_tile_down(
        &mut self,
        layer_index: usize,
        tile: LiveTile,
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
        mapping.deactivate = trigger_target(slot, TriggerAction::NoteOff);
        let transpose_offset = self.play_transpose_offset_for_layer(layer_index);
        let route = |intent: TileTriggerIntent| {
            let mapped = map_intents_to_musical_events(&[intent], &mapping);
            let mut routed = route_tile_events(
                &mapped.events,
                &mapped.event_intents,
                self.layers.get(layer_index).map(NativeLayer::lanes),
                transpose_offset,
            );
            tag_layer(&mut routed, layer_index);
            (routed, mapped.intents)
        };
        // A press whose mapping starts no note, as at intensity 0, holds no key: it plays the
        // tile's note-off, which as a step's drops the tile's waiting copies and its Arp key.
        let (mut down, started) = route(intent.clone());
        for event in &mut down {
            if let LinkEvent::Press(press) = event {
                press.key.player = press.key.player.live();
                press.live_tile = Some(tile);
            }
        }
        if started.is_empty() {
            self.start_link_routing();
            let arp = self.layers[layer_index].link.arp.mode != ArpMode::None;
            self.drop_released_tiles(layer_index, &down, arp);
            return (
                self.play_through_arp(layer_index, down, self.arp_now()),
                started,
            );
        }
        let release = route(up).0.into_iter().find_map(|event| match event {
            LinkEvent::Release(LinkRelease { key, .. }) => Some(LinkRelease {
                key: KeyRelease { live: true, ..key },
                live_tile: Some(tile),
            }),
            _ => None,
        });
        if let Some(press) = down.iter().rev().find_map(LinkEvent::press) {
            self.layers[layer_index].played_tile = Some(TilePlace::of_intent(&press.intent));
        }
        let stamp = self
            .layers
            .get(layer_index)
            .map_or(0, |layer| layer.link.tile_delay_stamp(intent.x, intent.y));
        let played = self.hold_live_key(layer_index, (tile, stamp), down, release, span);
        (played, started)
    }

    /// Holds a live key down: `down` plays now through the layer's Arp, its Retrig copies by Delay
    /// Stamp `stamp` (0 for none) split `span`, and `release` lets it up.
    fn hold_live_key(
        &mut self,
        layer_index: usize,
        (tile, stamp): (LiveTile, u8),
        mut down: Vec<LinkEvent>,
        release: Option<LinkRelease>,
        span: Option<StepSpan>,
    ) -> RoutedMusicalEvents {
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
            self.queue_link_events(layer_index, copies, &down, Some(tile));
        }
        #[cfg(test)]
        let sounded = down
            .iter()
            .filter_map(LinkEvent::press)
            .map(|press| (press.key.slot, press.key.note, press.key.pad))
            .collect();
        self.live_keys.push(LiveKey {
            layer: layer_index,
            tile,
            release,
            #[cfg(test)]
            sounded,
        });
        self.play_through_arp(layer_index, down, self.arp_now())
    }

    /// Lets up `layer_index`'s live key `tile` holds, if it is down: its Retrig copies still
    /// to come go, and its releases play through the layer's Arp, which lets the key go.
    fn let_up_live_key(&mut self, layer_index: usize, tile: LiveTile) -> RoutedMusicalEvents {
        let mut releases = Vec::new();
        let mut was_down = false;
        self.live_keys.retain(|key| {
            if (key.layer, key.tile) != (layer_index, tile) {
                return true;
            }
            was_down = true;
            releases.extend(key.release.map(LinkEvent::Release));
            false
        });
        if !was_down {
            return RoutedMusicalEvents::default();
        }
        if let Some(queue) = self.delayed_link_events.get_mut(layer_index) {
            queue.retain(|entry| entry.live_tile != Some(tile));
        }
        self.play_through_arp(layer_index, releases, self.arp_now())
    }

    /// Whether `tile`'s live key on `layer_index` pressed `slot`'s key `pitch` on `pad` when it
    /// went down.
    #[cfg(test)]
    pub(super) fn live_key_sounded(
        &self,
        (layer_index, tile): (usize, LiveTile),
        slot: u8,
        pitch: u8,
        pad: Pad,
    ) -> bool {
        self.live_keys.iter().any(|key| {
            (key.layer, key.tile) == (layer_index, tile)
                && key.sounded.contains(&(slot, pitch, pad))
        })
    }

    /// The live keys down, as their layer and the releases that let them up.
    #[cfg(test)]
    pub(super) fn live_key_releases(&self) -> impl Iterator<Item = (usize, &[LinkRelease])> {
        self.live_keys
            .iter()
            .map(|key| (key.layer, key.release.as_slice()))
    }

    /// The live keys down, as their layer and the tile that holds them.
    #[cfg(test)]
    pub(super) fn live_key_tiles(&self) -> impl Iterator<Item = (usize, LiveTile)> + '_ {
        self.live_keys.iter().map(|key| (key.layer, key.tile))
    }

    /// The keys the live keys hold down themselves, as the releases that would let them up: on an
    /// Arp layer a live key only strikes turns.
    pub(super) fn keys_held_live(&self) -> Box<[KeyRelease]> {
        self.live_keys
            .iter()
            .filter(|key| self.layers[key.layer].link.arp.mode == ArpMode::None)
            .filter_map(|key| Some(key.release?.key))
            .filter(|release| !self.held_keys.has_forgotten(release))
            .collect()
    }

    /// Keeps of every Arp pool only the keys a live key of its layer holds, as Play from Stopped
    /// keeps the live keys down.
    pub(super) fn keep_live_arp_keys(&mut self) {
        let live_keys = std::mem::take(&mut self.live_keys);
        self.keep_arp_keys(|layer, press| hold_arp_key(&live_keys, layer, press));
        self.live_keys = live_keys;
    }
}
