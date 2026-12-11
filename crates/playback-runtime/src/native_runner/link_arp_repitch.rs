//! A pitch move on a layer whose Arp is on, while the layer maps its tiles through its scale both
//! before and after, keeps it arpeggiating: every key its instruments hold ends, as at a drain,
//! but its Arp pools, its live keys and its MIDI Notes In keys stay down. Each tile's key in a
//! pool moves to the pitch its tile plays now, and the release of its live key and the last note
//! of its mono scan lane with it, so the next turn plays the new pitches in the pattern's place
//! and the tile's Off still lets its key go; a Notes In key keeps its own note. Releases still
//! waiting for a tile's Delay Stamp land at once and the presses still to come go, as at a drain.

use super::instrument_runtime::trigger_target;
use super::link_arp_order::NoteId;
use super::modulation::sampler::press_at_lanes;
use super::modulation::RoutedMusicalEvents;
use super::{ArpMode, NativeRunner, GRID_HEIGHT, GRID_WIDTH};
use platform_core::{
    compute_degree, map_intents_to_musical_events, MusicalEvent, TileTriggerIntent,
    TileTriggerKind, TriggerAction,
};

/// A pool key a pitch move moved: its slot, and its pitch and pad before and after.
type Moved = (u8, (u8, Option<u8>), (u8, Option<u8>));

impl NativeRunner {
    /// Whether a pitch move of `layer_index` keeps its keys down: its Arp is on and no drain waits
    /// for its step.
    pub(super) fn arp_keeps_keys(&self, layer_index: usize) -> bool {
        self.layers.get(layer_index).is_some_and(|layer| {
            layer.link.arp.mode != ArpMode::None && layer.pending_drain.is_none()
        })
    }

    /// What a pitch move of `layer_index` whose Arp keeps its keys plays: the release of every
    /// key the `slots` bit mask holds, but another layer's live key held without an Arp, and the
    /// releases its queue still waited for.
    pub(super) fn repitch_arp_layer(
        &mut self,
        layer_index: usize,
        slots: u16,
    ) -> RoutedMusicalEvents {
        #[cfg(test)]
        self.test_layer_drains.push((layer_index, slots));
        let waiting = self.clear_delayed_link_events_for_layer(layer_index);
        self.let_go_of_arp_keys(layer_index, &waiting);
        self.hold_arp_windows(layer_index, Vec::new(), None);
        let moved = self.repitch_arp_pools(layer_index);
        let renamed = |slot: u8, pitch: u8, pad: Option<u8>| {
            moved
                .iter()
                .find(|(s, from, _)| {
                    (*s, from.0) == (slot, pitch) && pad.is_none_or(|pad| from.1 == Some(pad))
                })
                .map(|(_, _, to)| *to)
        };
        self.repitch_live_tile_keys(layer_index, renamed);
        self.layers[layer_index]
            .mono_lanes
            .repitch(|slot, pitch| renamed(slot, pitch, None).map(|(pitch, _)| pitch));
        let mut drained = RoutedMusicalEvents {
            keys: waiting,
            ..RoutedMusicalEvents::default()
        };
        let live_keys = std::mem::take(&mut self.live_keys);
        let kept = |slot: u8, pitch, pad| {
            slots >> slot & 1 == 0
                || live_keys.iter().any(|key| {
                    key.layer != layer_index
                        && self.layers[key.layer].link.arp.mode == ArpMode::None
                        && key.holds(slot, pitch, pad)
                })
        };
        self.held_keys.release_all_but(kept, &mut drained);
        self.live_keys = live_keys;
        drained
    }

    /// Moves each tile's key in the layer's pools to the pitch its tile plays now, keeping each
    /// pattern's place, and returns the keys it moved.
    fn repitch_arp_pools(&mut self, layer_index: usize) -> Vec<Moved> {
        let struck = self.struck_keys();
        let layer = &self.layers[layer_index];
        let (arp, sense) = (layer.link.arp, &layer.link);
        let profile = layer.engine.interpretation_profile();
        let mut mapping = layer.engine.mapping_config().clone();
        mapping.activate = trigger_target(0, TriggerAction::NoteOn, mapping.activate.velocity);
        let mut moved = Vec::new();
        for (slot, pool) in self.link_arp.pools[layer_index].iter_mut().enumerate() {
            let upcoming = pool.upcoming(&arp, struck);
            let first = moved.len();
            for key in &mut pool.keys {
                let Some(source) = &mut key.press.lane_source else {
                    continue;
                };
                let intent = &mut source.intent;
                intent.degree =
                    compute_degree(GRID_WIDTH, GRID_HEIGHT, intent.x, intent.y, profile);
                let on = TileTriggerIntent {
                    kind: TileTriggerKind::Activate,
                    ..intent.clone()
                };
                let Some(MusicalEvent::NoteOn { note, .. }) =
                    map_intents_to_musical_events(&[on], &mapping).events.pop()
                else {
                    continue;
                };
                let from = (key.press.pitch, key.press.sound.pad());
                key.press.pitch = note;
                if let Some(again) = press_at_lanes(&key.press, &self.instruments, sense) {
                    key.press.sound = again.sound;
                }
                moved.push((slot as u8, from, (note, key.press.sound.pad())));
            }
            let mut seen = Vec::with_capacity(pool.keys.len());
            pool.keys.retain(|key| {
                let id = (key.press.pitch, key.press.sound.pad());
                let first_of_its_key = !seen.contains(&id);
                seen.push(id);
                first_of_its_key
            });
            let rename = |id: NoteId| {
                moved[first..]
                    .iter()
                    .find(|(_, from, _)| *from == (id.0, id.1))
                    .map_or(id, |(_, _, to)| (to.0, to.1, id.2))
            };
            pool.last = pool.last.map(rename);
            if let Some(upcoming) = upcoming {
                pool.follow(upcoming.into_iter().map(rename).collect(), &arp, struck);
            }
        }
        moved
    }
}
