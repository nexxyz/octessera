//! What the Arp pools need while the fuzz plays: every key in a pool has something down behind
//! it, and every live key down on a layer whose Arp is on is in its instrument's pool.

use super::super::*;
use super::bounds::Shown;
use super::Run;
use crate::native_runner::held_keys::KeyEvent;
use std::collections::BTreeSet;

impl Run {
    /// Fails once a key in a layer's Arp pool has had nothing down behind it, a lit tile, a
    /// queued release, a finger or a Notes In key, for longer than a held key's grace; a Retrig
    /// hit's key is down for its window.
    pub(super) fn check_arp_pools(
        &mut self,
        at: &str,
        strict: bool,
        shown: &[Shown],
        keyboard: &[(u8, u8)],
    ) {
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

    /// Fails when a live key, a finger's or a Notes In key, is down on a layer whose Arp is on
    /// but missing from its instrument's pool, unless a Retrig copy of it still waits to bring it
    /// back, a drain waits to forget it, or an Off that may name it reaches the pool otherwise:
    /// any of the layer's rows sending note-offs to that instrument, or another live key or tile
    /// of that pitch let up, since any Off of a key ends it; pads, which a restamp takes out, are
    /// left to the forward check.
    pub(super) fn check_live_keys_pooled(&self, at: &str) {
        let runner = &self.runner;
        let names = |slot: u8, pitch: u8, pad: Option<u8>| {
            move |press: &crate::native_runner::held_keys::KeyPress| {
                (press.slot, press.pitch) == (slot, pitch)
                    && pad.is_none_or(|pad| press.sound.pad() == Some(pad))
            }
        };
        let downs = runner.live_key_releases().collect::<Vec<_>>();
        for (layer, releases) in &downs {
            let layer = *layer;
            let link = &runner.layers[layer];
            if link.link.arp.mode == ArpMode::None || link.pending_drain.is_some() {
                continue;
            }
            for release in *releases {
                let KeyEvent::Release {
                    slot, pitch, pad, ..
                } = *release
                else {
                    continue;
                };
                let rows = [
                    (link.link.activate_slot, link.link.activate_action),
                    (link.link.stable_slot, link.link.stable_action),
                    (link.link.deactivate_slot, link.link.deactivate_action),
                ];
                let own_off = rows.contains(&(usize::from(slot), TriggerAction::NoteOff));
                let shared = downs
                    .iter()
                    .filter(|(other, _)| *other == layer)
                    .flat_map(|(_, releases)| releases.iter())
                    .filter(|other| {
                        matches!(other, KeyEvent::Release { slot: s, pitch: p, .. }
                            if (*s, *p) == (slot, pitch))
                    })
                    .count()
                    > 1;
                // Another tile of the layer on that pitch, let up by its own finger, ends the key.
                let pitch_shared = self
                    .pitch_table(layer)
                    .iter()
                    .filter(|tile| **tile == Some(pitch))
                    .count()
                    > 1;
                // Restamping a Drum or Sampler tile takes that pad's keys out by design.
                let pads = matches!(
                    runner.instruments[usize::from(slot)].kind,
                    InstrumentType::Drum | InstrumentType::Sampler
                );
                if own_off || shared || pitch_shared || pads {
                    continue;
                }
                let pooled = runner.link_arp.pools[layer][usize::from(slot)]
                    .keys
                    .iter()
                    .any(|key| names(slot, pitch, pad)(&key.press));
                let coming = runner.delayed_link_events[layer]
                    .iter()
                    .flat_map(|entry| entry.events.presses())
                    .any(names(slot, pitch, pad));
                assert!(
                    pooled || coming,
                    "{at}: layer {layer}'s live key on slot {slot} pitch {pitch} is down but not \
                     in its Arp pool"
                );
            }
        }
    }
}
