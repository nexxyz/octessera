//! A pitch move on a layer whose Arp is on, while the layer maps its tiles through its scale both
//! before and after, keeps it arpeggiating: every key its instruments hold ends, as at a drain,
//! but its Arp pools, its live keys and its MIDI Notes In keys stay down. Each tile's key in a
//! pool moves to the pitch its tile plays now, and the release of its live key and the last note
//! of its mono scan lane with it, so the next turn plays the new pitches in the pattern's place
//! and the tile's Off still lets its key go; a Notes In key keeps its own note, also one a tile
//! or finger pressed the same pitch as. The layer's queue
//! flushes as at its step: the releases still waiting let their keys go first, and a Retrig key
//! whose later hits go stays until its Off, or comes back if its window closed already.

use super::held_keys::KeyEvent;
use super::instrument_runtime::trigger_target;
use super::link_arp_order::{rank, NoteId};
use super::link_arp_pool::PassNotes;
use super::modulation::tile_routing::press_at_lanes;
use super::modulation::RoutedMusicalEvents;
use super::{ArpMode, NativeRunner, GRID_HEIGHT, GRID_WIDTH};
use platform_core::{
    compute_degree, map_intents_to_musical_events, MappingConfig, MusicalEvent, TileTriggerIntent,
    TileTriggerKind, TriggerAction,
};

/// A pool key a pitch move moved: its slot and tile, and its pitch and pad voice before and after.
struct Moved {
    slot: u8,
    tile: usize,
    from: (u8, Option<u8>),
    to: (u8, Option<u8>),
}

impl NativeRunner {
    /// Whether a pitch move of `layer_index` keeps its keys down: its Arp is on and no drain waits
    /// for its step.
    pub(super) fn arp_keeps_keys(&self, layer_index: usize) -> bool {
        self.layers.get(layer_index).is_some_and(|layer| {
            layer.link.arp.mode != ArpMode::None && layer.pending_drain.is_none()
        })
    }

    /// What a pitch move of `layer_index` whose Arp keeps its keys plays: the release of every
    /// key the `slots` bit mask holds, but another layer's live key held without an Arp.
    pub(super) fn repitch_arp_layer(
        &mut self,
        layer_index: usize,
        slots: u16,
    ) -> RoutedMusicalEvents {
        #[cfg(test)]
        self.test_layer_drains.push((layer_index, slots));
        let waiting = self.flush_link_events_at(layer_index, self.arp_now());
        self.let_go_of_arp_keys(layer_index, &waiting);
        let moved = self.repitch_arp_pools(layer_index);
        // A tile whose key merged into another tile's follows that key.
        let renamed = |slot: u8, tile: usize, pitch: u8, pad_voice: Option<u8>| {
            let names = |moved: &&Moved| {
                (moved.slot, moved.from.0) == (slot, pitch)
                    && pad_voice.is_none_or(|pad_voice| moved.from.1 == Some(pad_voice))
            };
            let mut keys = moved.iter().filter(names);
            keys.clone()
                .find(|moved| moved.tile == tile)
                .or_else(|| keys.next())
                .map(|moved| moved.to)
        };
        self.repitch_live_tile_keys(layer_index, renamed);
        self.layers[layer_index]
            .mono_lanes
            .repitch(|slot, tile, pitch| renamed(slot, tile, pitch, None).map(|(pitch, _)| pitch));
        let mut drained = RoutedMusicalEvents::default();
        let live_keys = std::mem::take(&mut self.live_keys);
        let kept = |slot: u8, pitch, pad_voice| {
            slots >> slot & 1 == 0
                || live_keys.iter().any(|key| {
                    key.layer != layer_index
                        && self.layers[key.layer].link.arp.mode == ArpMode::None
                        && key.holds(slot, pitch, pad_voice)
                })
        };
        self.held_keys.release_all_but(kept, &mut drained);
        // A turn at an old pitch may still be on its way out of this pulse, after the keys above: of a
        // key that moved, or of one the queue let go.
        let moved = moved.iter().map(|moved| KeyEvent::Release {
            slot: moved.slot,
            pitch: moved.from.0,
            pad_voice: moved.from.1,
            tile: Some(moved.tile as u8),
            finger: None,
        });
        drained
            .keys
            .extend(moved.chain(waiting).filter(|event| match event {
                KeyEvent::Release {
                    slot,
                    pitch,
                    pad_voice,
                    ..
                } => !kept(*slot, *pitch, *pad_voice),
                _ => false,
            }));
        self.live_keys = live_keys;
        drained
    }

    /// Moves each tile's key in the layer's pools to the pitch its tile plays now, keeping each
    /// pattern's place, and returns the keys it moved.
    fn repitch_arp_pools(&mut self, layer_index: usize) -> Vec<Moved> {
        let struck = self.struck_keys();
        let transpose_offset = self.play_transpose_offset_for_layer(layer_index);
        let layer = &self.layers[layer_index];
        let (arp, sense) = (layer.link.arp, &layer.link);
        let profile = layer.engine.interpretation_profile();
        let mapping = layer.engine.mapping_config();
        // Every row that plays a note maps a tile to the same pitch; with none, only the Live Inst
        // plays the layer's tiles, as a press does.
        let row = [
            (TileTriggerKind::Activate, &mapping.activate),
            (TileTriggerKind::Stable, &mapping.stable),
            (TileTriggerKind::Deactivate, &mapping.deactivate),
        ]
        .into_iter()
        .find_map(|(kind, target)| (target.action != TriggerAction::None).then_some(kind));
        let live_only;
        let (kind, mapping) = match row {
            Some(kind) => (kind, mapping),
            None => {
                live_only = MappingConfig {
                    activate: trigger_target(0, TriggerAction::NoteOn),
                    ..mapping.clone()
                };
                (TileTriggerKind::Activate, &live_only)
            }
        };
        let pools = &mut self.link_arp.pools[layer_index];
        let intents = pools
            .iter_mut()
            .flat_map(|pool| pool.all_keys_mut())
            .filter_map(|key| key.press.lane_source.as_mut())
            .map(|source| {
                let intent = &mut source.intent;
                intent.degree =
                    compute_degree(GRID_WIDTH, GRID_HEIGHT, intent.x, intent.y, profile);
                TileTriggerIntent {
                    kind,
                    ..intent.clone()
                }
            })
            .collect::<Vec<_>>();
        let mut notes = map_intents_to_musical_events(&intents, mapping)
            .events
            .into_iter()
            .filter_map(|event| match event {
                MusicalEvent::NoteOn { note, .. } | MusicalEvent::NoteOff { note, .. } => {
                    Some(note)
                }
                MusicalEvent::Cc { .. } => None,
            });
        let mut moved = Vec::with_capacity(intents.len());
        for (slot, pool) in pools.iter_mut().enumerate() {
            let pass = pool.pass_notes(&arp, struck);
            let first = moved.len();
            let playing = pool
                .keys
                .iter()
                .filter(|key| key.press.lane_source.is_some());
            let playing = first + playing.count();
            for key in pool.all_keys_mut() {
                let Some(source) = &key.press.lane_source else {
                    continue;
                };
                let tile = source.intent.y * GRID_WIDTH + source.intent.x;
                let Some(note) = notes.next() else {
                    break;
                };
                let from = key.id();
                key.press.pitch = note;
                let again = press_at_lanes(&key.press, &self.instruments, sense, transpose_offset);
                if let Some(again) = again {
                    key.press.sound = again.sound;
                }
                moved.push(Moved {
                    slot: slot as u8,
                    tile,
                    from,
                    to: key.id(),
                });
            }
            pool.settle_moved_keys();
            // A covered key played nothing, so its move takes no note along.
            let rename = |note: NoteId| {
                moved[first..playing]
                    .iter()
                    .find(|moved| moved.from == (note.0, note.1))
                    .map_or(note, |moved| (moved.to.0, moved.to.1, note.2))
            };
            pool.last = pool.last.map(rename);
            let played = pool
                .played
                .and(pool.last)
                .and_then(|(pitch, pad_voice, shift)| {
                    let key = pool
                        .keys
                        .iter()
                        .find(|key| key.id() == (pitch, pad_voice))?;
                    Some(rank(arp.mode, &key.press, shift))
                });
            pool.played = played.or(pool.played);
            if let Some(pass) = pass {
                let notes = pass.notes.into_iter().map(rename).collect();
                let played = pass.played.and(pool.played);
                pool.follow(
                    PassNotes {
                        notes,
                        played,
                        ..pass
                    },
                    &arp,
                    struck,
                );
            }
        }
        moved
    }
}
