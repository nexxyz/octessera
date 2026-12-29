//! What the Arp pools need while the fuzz plays: every key in a pool has something down behind
//! it, and every live key down on a layer whose Arp is on is in its instrument's pool.

use super::super::*;
use super::bounds::Shown;
use super::Run;
use crate::native_runner::held_keys::KeyPress;
use crate::native_runner::link_events::{LinkEvent, LinkPress};
use crate::native_runner::pad::Pad;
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
                    .flat_map(|pool| pool.keys.iter().chain(&pool.covered))
                    .filter(|key| key.until.is_none())
                    .map(move |key| (layer, key.press.clone()))
            })
            .collect::<Vec<_>>();
        let mut still = BTreeSet::new();
        for (layer, press) in pooled {
            let KeyPress {
                slot, note, pad, ..
            } = press.key;
            let live = (self.runner.live_key_releases())
                .flat_map(|(_, releases)| releases)
                .any(|release| {
                    (release.key.slot, release.key.note) == (slot, note)
                        && (release.key.pad.is_none() || release.key.pad == pad)
                });
            let voice = pad.and_then(|pad| self.runner.pad_voices(usize::from(slot))[pad.index()]);
            if live
                || self.backs(
                    (slot, note, voice),
                    (
                        press.key.player.layer(),
                        press.tile().map(|tile| tile as u8),
                    ),
                    press.key.player.is_live(),
                    shown,
                    keyboard,
                )
            {
                continue;
            }
            let entry = (layer, slot, note, pad);
            still.insert(entry);
            let since = *self.unbacked_arp.entry(entry).or_insert(self.pulses);
            let grace = self.grace_pulses(
                usize::from(press.key.slot),
                press.key.player.layer(),
                strict,
            );
            assert!(
                self.pulses - since <= grace,
                "{at}: layer {layer}'s Arp pool keeps slot {} pitch {} from {:?} with nothing \
                 down behind it for {} pulses, more than its grace of {grace}",
                slot,
                note,
                (
                    press.key.player.layer(),
                    press.tile().map(|tile| tile as u8)
                ),
                self.pulses - since,
            );
        }
        self.unbacked_arp.retain(|key, _| still.contains(key));
    }

    /// Fails when a live key, a finger's or a Notes In key, is down on a layer whose Arp is on
    /// but missing from its instrument's pool, unless a Retrig copy of it still waits to bring it
    /// back or a drain waits to forget it, or since it was last seen there a Reset
    /// Instrument took it out, or its press played nothing. Another holder's press or release of its
    /// pitch, a tile's or a finger's, never excuses it.
    pub(super) fn check_live_keys_pooled(&mut self, at: &str) {
        for (layer, pools) in self.runner.link_arp.pools.iter_mut().enumerate() {
            for (slot, pool) in pools.iter_mut().enumerate() {
                let slot = slot as u8;
                for (pitch, pad) in std::mem::take(&mut pool.dropped_log) {
                    self.arp_dropped.insert((layer, slot, pitch, pad));
                }
            }
        }
        let runner = &self.runner;
        let names = |slot: u8, pitch: u8, pad: Option<Pad>| {
            move |press: &LinkPress| {
                (press.key.slot, press.key.note) == (slot, pitch)
                    && pad.is_none_or(|pad| press.key.pad == Some(pad))
            }
        };
        let mut returned_keys = Vec::new();
        for ((layer, releases), (_, finger)) in
            runner.live_key_releases().zip(runner.live_key_fingers())
        {
            let link = &runner.layers[layer];
            if link.link.arp.mode == ArpMode::None || link.pending_drain.is_some() {
                continue;
            }
            for release in releases {
                let (slot, pitch, pad) = (release.key.slot, release.key.note, release.key.pad);
                let key = (layer, slot, pitch, pad);
                let pool = &runner.link_arp.pools[layer][usize::from(slot)];
                let mut pooled = pool.keys.iter().chain(&pool.covered).map(|key| &key.press);
                if pooled
                    .any(|press| press.finger == Some(finger) && names(slot, pitch, pad)(press))
                {
                    returned_keys.push(key);
                    continue;
                }
                let coming = runner.delayed_link_events[layer]
                    .iter()
                    .flat_map(|entry| &entry.events)
                    .filter_map(LinkEvent::press)
                    .any(|press| press.finger == Some(finger) && names(slot, pitch, pad)(press));
                let dropped = self.arp_dropped.contains(&key);
                let unsounded = !runner.live_key_sounded((layer, finger), slot, pitch, pad);
                assert!(
                    coming || dropped || unsounded,
                    "{at}: layer {layer}'s live key of {finger:?} on slot {slot} pitch {pitch} pad {pad:?} is \
                     down but not in its Arp pool, and nothing let it go"
                );
            }
        }
        for (layer, slot, pitch, pad) in returned_keys {
            self.arp_dropped.remove(&(layer, slot, pitch, pad));
        }
        // An excuse lasts only while a live key it names is down, so a later press of that key
        // that fails to join its pool is not excused by an old reset.
        let down = runner
            .live_key_releases()
            .flat_map(|(layer, releases)| releases.iter().map(move |release| (layer, release)))
            .map(|(layer, release)| (layer, release.key.slot, release.key.note, release.key.pad))
            .collect::<Vec<_>>();
        let held = |(layer, slot, pitch, pad): &(usize, u8, u8, Option<Pad>)| {
            down.iter().any(|key| {
                (key.0, key.1, key.2) == (*layer, *slot, *pitch)
                    && (pad.is_none() || key.3.is_none() || key.3 == *pad)
            })
        };
        self.arp_dropped.retain(held);
    }
}
