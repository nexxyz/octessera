//! Drains end held keys outside a source's own note-offs: a layer's gate closing, behavior change,
//! scan change or pitch move releases every key its target instruments hold, from any source, and
//! empties its Arp pools, though a closing gate leaves the Notes In keys down; another layer's live key it forgets leaves that layer's pool. A pitch
//! move of a layer whose Arp is on, mapping through its scale before and after, keeps its pools,
//! live keys and Notes In keys and moves its tiles' keys to their new pitches instead (see
//! `link_arp_repitch`). Panic, a patch load and Stop release every key and empty every pool;
//! Pause, Play from Stopped, an external Start and a resync keep only the live keys and their
//! pool keys, as Pause Layer, Restart Layer and a setting that starts the world over
//! do on their layer; a world that starts over under a scan line drains nothing, as the line plays on. Releases still waiting for a tile's Delay Stamp land with the drain. A layer's
//! drain lands before its next step: at once from an edit, and at that step, before the engine
//! steps, from a pitch move or a step's own modulation.

use super::held_keys::KeyEvent;
use super::link_events::LinkEvent;
use super::live_keys::{held_without_arp, hold_arp_key};
use super::modulation::RoutedMusicalEvents;
use super::player::{Drain, Spares};
use super::slot_control::ControlValue;
use super::tick_keys::{dedupe_note_ons, releases_before_presses};
use super::{ArpMode, NativeRunner};
use platform_core::MusicalEvent;

pub(super) const ALL_NOTES_OFF: u8 = 123;

impl NativeRunner {
    /// Lands `events` and plays them through the held keys.
    pub(super) fn sound_keys(&mut self, events: &mut RoutedMusicalEvents) {
        self.land_keys(&mut events.keys);
        self.play_landed_keys(events);
    }

    /// Plays `events`, whose keys have landed, through the held keys into their output lanes,
    /// every release of a key before its presses, after merging the tick's duplicates.
    pub(super) fn play_landed_keys(&mut self, events: &mut RoutedMusicalEvents) {
        releases_before_presses(&mut events.keys);
        dedupe_note_ons(events, &self.instruments);
        let bpm = self.clock_bpm();
        let mut keys = std::mem::take(&mut events.keys).into_iter().peekable();
        while keys.peek().is_some() {
            let run = std::iter::from_fn(|| keys.next_if(|key| !key.is_control()));
            let (live_keys, layers) = (&self.live_keys, &self.layers);
            let instruments = &self.instruments;
            let held_live = |slot, note, voice| {
                held_without_arp(live_keys, layers, instruments, (slot, note, voice))
            };
            let land = |press: &_| super::note_gate::land_press(press, instruments, bpm);
            self.held_keys.play(run, land, held_live, events);
            let Some(KeyEvent::Control(control)) = keys.next() else {
                continue;
            };
            let Some(place) = control.place(&self.instruments) else {
                continue;
            };
            if let ControlValue::Bend(share) = control.value {
                let slot = usize::from(control.slot);
                self.hand_over_played_bend(slot);
                self.play_lane_bend(slot, share, events);
            } else {
                control.send_filter(place, events);
            }
        }
        for event in &events.midi {
            if let MusicalEvent::NoteOn { channel, .. } = event {
                self.transport.midi_channels_sounded |= 1 << (channel & 15);
            }
        }
    }

    pub(super) fn drain_layer_owned_notes(&mut self, layer_index: usize) {
        self.drain_layer_notes(layer_index, self.layer_target_slots(layer_index));
    }

    /// Drains the layer and releases every key the `slots` bit mask holds, before the layer's
    /// next notes. From a step's modulation it waits for the layer's next step, since the step's
    /// own presses sound after their modulation and would outlive a drain now.
    pub(super) fn drain_layer_notes(&mut self, layer_index: usize, slots: u16) {
        self.drain_layer(layer_index, slots, Spares::Nothing);
    }

    /// Drains the layer as its Trigger Gate closing does: as `drain_layer_owned_notes`, but the
    /// Notes In keys, on any layer, stay down and in their Arp pools, as the gate never stops
    /// them.
    pub(super) fn drain_layer_for_closed_gate(&mut self, layer_index: usize, slots: u16) {
        self.drain_layer(layer_index, slots, Spares::Keyboard);
    }

    /// Drains the layer as the transport pausing does every layer: its own notes end, while the
    /// live keys, a finger's or a keyboard's, stay down and in their Arp pools. What another layer
    /// plays on its instruments sounds on.
    pub(super) fn drain_layer_for_pause(&mut self, layer_index: usize) {
        let slots = self.layer_target_slots(layer_index);
        self.drain_layer(layer_index, slots, Spares::Live);
    }

    pub(super) fn drain_layer(&mut self, layer_index: usize, slots: u16, spares: Spares) {
        if self.transport.step_modulation {
            if let Some(layer) = self.layers.get_mut(layer_index) {
                layer.pending_drain_spares = match layer.pending_drain {
                    Some(_) => layer.pending_drain_spares.min(spares),
                    None => spares,
                };
                layer.pending_drain = Some(layer.pending_drain.unwrap_or(0) | slots);
            }
            return;
        }
        let mut drained = self.layer_drain(layer_index, slots, spares);
        self.sound_keys(&mut drained);
        self.pending_note_offs.extend(drained);
    }

    /// What draining the layer plays at its next step or press: the drain a step's modulation
    /// left for it, and its instruments' keys if its pitch mapping moved since it last played.
    pub(super) fn take_layer_drain(&mut self, layer_index: usize) -> RoutedMusicalEvents {
        match self.changed_pitch_mapping_targets(layer_index) {
            Some((slots, true)) if self.arp_keeps_keys(layer_index) => {
                self.repitch_arp_layer(layer_index, slots)
            }
            Some((slots, _)) => self.layer_drain(layer_index, slots, Spares::Nothing),
            None => self.take_pending_layer_drain(layer_index),
        }
    }

    /// The drain a step's modulation left for the layer, which lands before its queue does; a
    /// pitch move waits for the layer's step or press.
    pub(super) fn take_pending_layer_drain(&mut self, layer_index: usize) -> RoutedMusicalEvents {
        let pending = self
            .layers
            .get(layer_index)
            .is_some_and(|layer| layer.pending_drain.is_some());
        if pending {
            self.layer_drain(layer_index, 0, Spares::Live)
        } else {
            RoutedMusicalEvents::default()
        }
    }

    /// What draining `layer_index` plays: its Arp pools empty, its live keys and queued presses go,
    /// their releases land, its mono lanes and its scan line forget what they saw, and every key the
    /// `slots` bit mask holds is released, with those of a drain still waiting for its step. With
    /// `spares`, as far as a drain waiting for its step spares them too, live keys and other
    /// layers' stay down.
    pub(super) fn layer_drain(
        &mut self,
        layer_index: usize,
        mut slots: u16,
        mut spares: Spares,
    ) -> RoutedMusicalEvents {
        if let Some(layer) = self.layers.get_mut(layer_index) {
            if let Some(pending) = layer.pending_drain.take() {
                slots |= pending;
                spares = spares.min(layer.pending_drain_spares);
            }
            layer.pending_drain_spares = Spares::Nothing;
            layer.mono_lanes.forget();
            layer.engine.forget_drained_notes();
        }
        #[cfg(test)]
        self.test_layer_drains.push((layer_index, slots));
        self.forget_live_keys(layer_index, slots, spares);
        if spares != Spares::Nothing {
            self.keep_live_arp_hits(layer_index);
        }
        self.drain_link_arp_pools(layer_index, spares);
        let mut drained = RoutedMusicalEvents {
            keys: self
                .clear_delayed_link_events_for_layer(layer_index)
                .into_iter()
                .map(KeyEvent::from)
                .collect(),
            ..RoutedMusicalEvents::default()
        };
        drained.keys.push(KeyEvent::ReleaseAll {
            slots,
            drain: Drain {
                layer: layer_index as u8,
                spares,
            },
        });
        if spares == Spares::Nothing {
            self.forget_keyboard_notes(Some(layer_index), slots);
        }
        drained
    }

    /// Before a drain drops the layer's queue: a live key between two of its Retrig hits comes back
    /// into its Arp pool, and every key there stays until its Off.
    fn keep_live_arp_hits(&mut self, layer_index: usize) {
        if self.layers[layer_index].link.arp.mode != ArpMode::None {
            let returning = self.delayed_link_events[layer_index]
                .iter()
                .flat_map(|entry| &entry.events)
                .filter_map(LinkEvent::press)
                .filter(|press| hold_arp_key(&self.live_keys, layer_index, press))
                .cloned()
                .collect();
            self.hold_arp_windows(layer_index, returning, None);
        }
    }

    pub(super) fn drain_all_layer_notes(&mut self) {
        self.drain_layers_and_their_queues();
        self.clear_all_link_arp_state();
        self.live_keys.clear();
        self.forget_keyboard_notes(None, 0);
        self.sustain_down = [false; super::LAYER_COUNT];
        let mut released = RoutedMusicalEvents::default();
        self.held_keys.release_all(&mut released);
        self.pending_note_offs.extend(released);
    }

    /// Drains every layer as Stop does but keeps the live keys down, a finger's or a keyboard's,
    /// what they hold and their keys in the Arp pools, except those a layer's drain still waiting
    /// for its next step or press lets go, as it would have. Everything else gets its note-off,
    /// which a One-Shot that ignores note-offs lets ring out, but for a key on a kept key's voice,
    /// which is only forgotten.
    pub(super) fn drain_all_but_live_keys(&mut self) {
        for layer_index in 0..self.layers.len() {
            let layer = &self.layers[layer_index];
            if let Some(slots) = layer.pending_drain {
                let spares = layer.pending_drain_spares;
                self.forget_live_keys(layer_index, slots, spares);
                if spares == Spares::Nothing {
                    self.forget_keyboard_notes(Some(layer_index), slots);
                }
            }
        }
        for layer_index in 0..self.layers.len() {
            self.keep_live_arp_hits(layer_index);
        }
        self.drain_layers_and_their_queues();
        self.keep_live_arp_keys();
        let mut released = RoutedMusicalEvents::default();
        let (live_keys, layers, instruments) = (&self.live_keys, &self.layers, &self.instruments);
        // A live key keeps its own key sounding, down or One-Shot, but the turns an Arp layer
        // strikes get their note-off like every other key.
        let held_live = |slot, note, voice| {
            held_without_arp(live_keys, layers, instruments, (slot, note, voice))
        };
        self.held_keys.release_all_but(held_live, &mut released);
        self.pending_note_offs.extend(released);
    }

    fn drain_layers_and_their_queues(&mut self) {
        for layer_index in 0..self.delayed_link_events.len() {
            self.clear_delayed_link_events_for_layer(layer_index);
        }
        for layer in &mut self.layers {
            layer.pending_drain = None;
            layer.pending_drain_spares = Spares::Nothing;
            layer.mono_lanes.forget();
            layer.engine.forget_drained_notes();
        }
    }

    /// Releases every key `slot` holds, from any source, as an instrument change ends its voices,
    /// and drains each layer that plays it, with every instrument that layer plays, so no queued
    /// press sounds the old instrument, no other instrument keeps a forgotten lane note, and a
    /// scan strikes its lit tiles again.
    pub(super) fn release_instrument_keys(&mut self, slot: usize) {
        self.release_left_thru_controls();
        let mut released = RoutedMusicalEvents::default();
        let slots = u32::try_from(slot)
            .ok()
            .and_then(|slot| 1_u16.checked_shl(slot))
            .unwrap_or(0);
        let mut drains = false;
        for layer in 0..self.layers.len() {
            if self.layer_target_slots(layer) & slots != 0 {
                self.drain_layer_owned_notes(layer);
                drains = true;
            }
        }
        // From a step's modulation the layers' drains end the slot's keys at their next step or
        // event, after the step's own presses.
        if drains && self.transport.step_modulation {
            return;
        }
        self.held_keys.release_slots(slots, &mut released);
        self.pending_note_offs.extend(released);
    }

    /// Stop's backstop: All Notes Off on every external MIDI channel that sounded since the last
    /// Stop, sent after the note-offs the transport reset queued.
    pub(super) fn queue_all_notes_off_for_sounded_midi_channels(&mut self) {
        let channels = std::mem::take(&mut self.transport.midi_channels_sounded);
        if !self.midi.enabled {
            return;
        }
        for channel in (0..16).filter(|channel| channels & (1 << channel) != 0) {
            self.pending_note_offs.midi.push(MusicalEvent::Cc {
                channel,
                controller: ALL_NOTES_OFF,
                value: 0,
            });
        }
    }
}
