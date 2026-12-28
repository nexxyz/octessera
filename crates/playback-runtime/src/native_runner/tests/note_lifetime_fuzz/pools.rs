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
            let key = (press.slot, press.pitch, press.sound.pad_voice());
            if self.backs(
                key,
                (press.layer.map(usize::from), press.origin),
                press.live,
                shown,
                keyboard,
            ) {
                continue;
            }
            let entry = (layer, key.0, key.1, key.2);
            still.insert(entry);
            let since = *self.unbacked_arp.entry(entry).or_insert(self.pulses);
            let grace = self.grace_pulses(
                usize::from(press.slot),
                press.layer.map(usize::from),
                strict,
            );
            assert!(
                self.pulses - since <= grace,
                "{at}: layer {layer}'s Arp pool keeps slot {} pitch {} from {:?} with nothing \
                 down behind it for {} pulses, more than its grace of {grace}",
                key.0,
                key.1,
                (press.layer.map(usize::from), press.origin),
                self.pulses - since,
            );
        }
        self.unbacked_arp.retain(|key, _| still.contains(key));
    }

    /// Fails when a live key, a finger's or a Notes In key, is down on a layer whose Arp is on
    /// but missing from its instrument's pool, unless a Retrig copy of it still waits to bring it
    /// back or a drain waits to forget it, or the pool let it go for a reason of its own since it
    /// was last seen there: a release naming it (any Off of a key ends it), a restamp of exactly
    /// its pad, or a press that played nothing. A tile's own press of the key does not bring the
    /// live key back.
    pub(super) fn check_live_keys_pooled(&mut self, at: &str) {
        for (layer, pools) in self.runner.link_arp.pools.iter_mut().enumerate() {
            for (slot, pool) in pools.iter_mut().enumerate() {
                let slot = slot as u8;
                for (pitch, pad_voice) in std::mem::take(&mut pool.let_go_log) {
                    self.arp_let_go.insert((layer, slot, pitch, pad_voice));
                }
                for (pitch, pad_voice) in std::mem::take(&mut pool.dropped_log) {
                    self.arp_restamped.insert((layer, slot, pitch, pad_voice));
                }
            }
        }
        let runner = &self.runner;
        let names = |slot: u8, pitch: u8, pad_voice: Option<u8>| {
            move |press: &crate::native_runner::held_keys::KeyPress| {
                (press.slot, press.pitch) == (slot, pitch)
                    && pad_voice.is_none_or(|pad_voice| press.sound.pad_voice() == Some(pad_voice))
            }
        };
        let mut returned_keys = Vec::new();
        for (layer, releases) in runner.live_key_releases() {
            let link = &runner.layers[layer];
            if link.link.arp.mode == ArpMode::None || link.pending_drain.is_some() {
                continue;
            }
            for release in releases {
                let KeyEvent::Release {
                    slot,
                    pitch,
                    pad_voice,
                    ..
                } = *release
                else {
                    continue;
                };
                let key = (layer, slot, pitch, pad_voice);
                let mut pooled = runner.link_arp.pools[layer][usize::from(slot)]
                    .keys
                    .iter()
                    .map(|pooled| &pooled.press)
                    .filter(|press| names(slot, pitch, pad_voice)(press))
                    .peekable();
                if pooled.peek().is_some() {
                    if pooled.any(|press| press.live || press.keyboard.is_some()) {
                        returned_keys.push(key);
                    }
                    continue;
                }
                let coming = runner.delayed_link_events[layer]
                    .iter()
                    .flat_map(|entry| entry.events.presses())
                    .any(names(slot, pitch, pad_voice));
                let off_reached = self.arp_let_go.contains(&key)
                    || self.arp_let_go.contains(&(layer, slot, pitch, None));
                let restamped = self.arp_restamped.contains(&key);
                let unsounded = !runner.live_key_sounded(layer, slot, pitch, pad_voice);
                assert!(
                    coming || off_reached || restamped || unsounded,
                    "{at}: layer {layer}'s live key on slot {slot} pitch {pitch} pad {pad_voice:?} is \
                     down but not in its Arp pool, and nothing let it go"
                );
            }
        }
        for (layer, slot, pitch, pad_voice) in returned_keys {
            self.arp_let_go.remove(&(layer, slot, pitch, pad_voice));
            self.arp_let_go.remove(&(layer, slot, pitch, None));
            self.arp_restamped.remove(&(layer, slot, pitch, pad_voice));
        }
        // An excuse lasts only while a live key it names is down, so a later press of that key
        // that fails to join its pool is not excused by an old release.
        let down = runner
            .live_key_releases()
            .flat_map(|(layer, releases)| releases.iter().map(move |release| (layer, release)))
            .filter_map(|(layer, release)| match *release {
                KeyEvent::Release {
                    slot,
                    pitch,
                    pad_voice,
                    ..
                } => Some((layer, slot, pitch, pad_voice)),
                _ => None,
            })
            .collect::<Vec<_>>();
        let held = |(layer, slot, pitch, pad_voice): &(usize, u8, u8, Option<u8>)| {
            down.iter().any(|key| {
                (key.0, key.1, key.2) == (*layer, *slot, *pitch)
                    && (pad_voice.is_none() || key.3.is_none() || key.3 == *pad_voice)
            })
        };
        self.arp_let_go.retain(held);
        self.arp_restamped.retain(held);
    }
}
