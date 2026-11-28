//! The live avenue: a tile a behavior plays at once puts a key down on its layer's Live Inst, and
//! the tile played up, or the finger let go, lets it up. A live key keeps the layer's pitch
//! mapping, Play Transpose, velocity and modulation, and plays the Arp and the On event's Retrig
//! as key expression while it is down; it skips the events' Inst, Trig, Delay and Trigger Prob,
//! a closed trigger gate included. Its key-up drops its Retrig copies and Arp turns still to come,
//! so a tap shorter than a step plays no copies.

use super::held_keys::KeyEvent;
use super::instrument_runtime::trigger_target;
use super::link_delay_queue::queue_delayed;
use super::modulation::{apply_sampler_assignments_for_instruments_routed, RoutedMusicalEvents};
use super::{NativeLinkLayer, NativeRunner, GRID_WIDTH, INSTRUMENT_COUNT};
use platform_core::{
    map_intents_to_musical_events, TileTriggerIntent, TileTriggerKind, TriggerAction,
};

/// A live key down: the layer and tile that pressed it, and the releases that let it up.
#[derive(Clone, Debug)]
pub(super) struct LiveKey {
    layer: usize,
    tile: u8,
    releases: Vec<KeyEvent>,
}

impl NativeLinkLayer {
    /// The instrument the layer's live presses play: its Live Inst, unless that is none.
    pub(super) fn live_target(&self) -> Option<usize> {
        (self.live_slot < INSTRUMENT_COUNT).then_some(self.live_slot)
    }
}

impl NativeRunner {
    /// Plays `layer_index`'s live tiles in order: an `Activate` puts its tile's key down, a
    /// `Deactivate` lets it up.
    pub(super) fn play_live_tiles(
        &mut self,
        layer_index: usize,
        tiles: &[TileTriggerIntent],
    ) -> RoutedMusicalEvents {
        let mut out = RoutedMusicalEvents::default();
        for intent in tiles {
            let tile = (intent.y * GRID_WIDTH + intent.x) as u8;
            out.extend(self.let_up_live_key(layer_index, tile));
            if intent.kind == TileTriggerKind::Activate {
                out.extend(self.put_live_key_down(layer_index, tile, intent));
            }
        }
        out
    }

    /// Lets up every live key tile `x`, `y` holds, on any layer, as its finger lets go, whichever
    /// layer or page takes the finger-up now; their releases go out with the next messages.
    pub(super) fn let_up_live_tile(&mut self, x: usize, y: usize) {
        let tile = (y * GRID_WIDTH + x) as u8;
        let layers = self
            .live_keys
            .iter()
            .filter(|key| key.tile == tile)
            .map(|key| key.layer)
            .collect::<Vec<_>>();
        let mut released = RoutedMusicalEvents::default();
        for layer_index in layers {
            released.extend(self.let_up_live_key(layer_index, tile));
        }
        self.sound_keys(&mut released);
        self.transpose.pending_note_offs.extend(released);
    }

    /// Forgets `layer_index`'s live keys, as a drain that released their sound does, so a late
    /// finger-up ends nothing struck since.
    pub(super) fn forget_live_keys(&mut self, layer_index: usize) {
        self.live_keys.retain(|key| key.layer != layer_index);
    }

    fn put_live_key_down(
        &mut self,
        layer_index: usize,
        tile: u8,
        intent: &TileTriggerIntent,
    ) -> RoutedMusicalEvents {
        let Some((slot, retrigger_count)) = self.layers.get(layer_index).and_then(|layer| {
            let link = &layer.link;
            Some((link.live_target()?, link.activate_timing.retrigger_count))
        }) else {
            return RoutedMusicalEvents::default();
        };
        let up = TileTriggerIntent {
            kind: TileTriggerKind::Deactivate,
            ..intent.clone()
        };
        let mut mapping = self.mapping_config_for_layer(layer_index);
        mapping.activate = trigger_target(slot, TriggerAction::NoteOn, mapping.activate.velocity);
        mapping.deactivate =
            trigger_target(slot, TriggerAction::NoteOff, mapping.deactivate.velocity);
        let transpose_offset = self.play_transpose_offset_for_layer(layer_index);
        let route = |intent: TileTriggerIntent| {
            let mapped = map_intents_to_musical_events(&[intent], &mapping);
            let routed = apply_sampler_assignments_for_instruments_routed(
                mapped.events,
                &mapped.event_intents,
                0,
                &self.instruments,
                self.layers.get(layer_index).map(|layer| &layer.link),
                transpose_offset,
            );
            #[cfg(test)]
            let routed = super::held_keys::tag_layer(routed, layer_index);
            routed
        };
        let down = route(intent.clone());
        let releases = route(up)
            .keys
            .into_iter()
            .filter(|event| matches!(event, KeyEvent::Release { .. }))
            .collect();
        if let Some(queue) = self.delayed_link_events.get_mut(layer_index) {
            for repeat in 1..=retrigger_count {
                queue_delayed(
                    queue,
                    u16::from(repeat),
                    down.clone(),
                    Some(tile),
                    #[cfg(test)]
                    self.held_keys.trace.releases,
                );
            }
        }
        self.live_keys.push(LiveKey {
            layer: layer_index,
            tile,
            releases,
        });
        self.play_through_arp(layer_index, down, Vec::new())
    }

    /// Lets up `layer_index`'s live key on `tile`, if it is down: its Retrig copies still to come
    /// go, and its releases play through the layer's Arp, which cuts the key's turns.
    pub(super) fn let_up_live_key(&mut self, layer_index: usize, tile: u8) -> RoutedMusicalEvents {
        let mut releases = Vec::new();
        let mut was_down = false;
        self.live_keys.retain(|key| {
            if (key.layer, key.tile) != (layer_index, tile) {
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
            queue.retain(|entry| entry.live_tile != Some(tile));
        }
        let released = RoutedMusicalEvents {
            keys: releases,
            ..RoutedMusicalEvents::default()
        };
        self.play_through_arp(layer_index, released, Vec::new())
    }
}
