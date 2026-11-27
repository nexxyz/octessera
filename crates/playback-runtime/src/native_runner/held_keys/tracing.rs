//! For tests: what the held keys can tell about themselves. Every press as it was struck, where
//! each key's On came from, and which keys are held by design: a press that waited for a Delay,
//! Retrig or Arp step while an Off of its key played lands after that Off, so its key stays held
//! until the key's next Off, Panic or Stop.

use super::{HeldKey, HeldKeys, KeyEvent, KeyPress, RoutedMusicalEvents, Sound};
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU64, Ordering};

/// The layer whose Link routed a key's On, and its tile or, on a scan, its lane.
pub(in crate::native_runner) type KeyOrigin = (Option<usize>, Option<u8>);

/// A press as its key, (slot, pitch, pad), and what it sounds.
pub(in crate::native_runner) type StruckKey = ((u8, u8, Option<u8>), Sound);

/// What the held keys record for tests.
#[derive(Clone, Debug, Default)]
pub(in crate::native_runner) struct Trace {
    /// Every press since tests last took them.
    pub(in crate::native_runner) struck: Vec<StruckKey>,
    /// When each key, (slot, pitch, pad), was last released, in releases played so far.
    released: BTreeMap<(u8, u8, Option<u8>), u64>,
}

/// What a held key records for tests.
#[derive(Clone, Copy, Debug)]
pub(super) struct KeyTrace {
    origin: KeyOrigin,
    by_design: bool,
}

/// Releases played so far in any runner; a press starting to wait takes the count.
static RELEASES: AtomicU64 = AtomicU64::new(0);

/// Stamps each press in `keys`, as it starts to wait, with the releases played so far.
pub(in crate::native_runner) fn stamp_waiting(keys: &mut [KeyEvent]) {
    let now = RELEASES.load(Ordering::Relaxed);
    for event in keys {
        if let KeyEvent::Press(press) = event {
            press.queued_at = Some(now);
        }
    }
}

/// Names `layer` as the one whose Link routed each press in `routed`.
pub(in crate::native_runner) fn tag_layer(
    mut routed: RoutedMusicalEvents,
    layer: usize,
) -> RoutedMusicalEvents {
    for event in &mut routed.keys {
        if let KeyEvent::Press(press) = event {
            press.layer = Some(layer);
        }
    }
    routed
}

impl HeldKeys {
    /// Records `press` as struck, and what its key will record.
    pub(super) fn trace_strike(&mut self, press: &KeyPress) -> KeyTrace {
        let key = (press.slot, press.pitch, press.sound.pad());
        self.trace.struck.push((key, press.sound.clone()));
        let by_design = press.queued_at.is_some_and(|queued| {
            self.trace.released.iter().any(|((slot, pitch, pad), at)| {
                (*slot, *pitch) == (press.slot, press.pitch)
                    && pad.is_none_or(|pad| press.sound.pad() == Some(pad))
                    && *at > queued
            })
        });
        KeyTrace {
            origin: (press.layer, press.origin),
            by_design,
        }
    }

    pub(super) fn trace_release(&mut self, slot: u8, pitch: u8, pad: Option<u8>) {
        let at = RELEASES.fetch_add(1, Ordering::Relaxed) + 1;
        self.trace.released.insert((slot, pitch, pad), at);
    }

    fn keys_on(&self, slot: u8) -> impl Iterator<Item = &HeldKey> {
        self.keys
            .get(usize::from(slot))
            .into_iter()
            .flatten()
            .flatten()
    }

    /// When each key `slot` holds by design was pressed, in presses counted so far.
    pub(in crate::native_runner) fn by_design(&self, slot: u8) -> Vec<u64> {
        self.keys_on(slot)
            .filter(|key| key.trace.by_design)
            .map(|key| key.pressed)
            .collect()
    }

    /// The pitches of the keys `slot` holds down: only a release ends them.
    pub(in crate::native_runner) fn held(&self, slot: u8) -> Vec<u8> {
        self.keys_on(slot)
            .filter(|key| key.holds)
            .map(|key| key.pitch)
            .collect()
    }

    /// Every key `slot` remembers: its pitch, what it sounds, whether it is held down, where its
    /// On came from and when it was last struck, in presses counted so far.
    pub(in crate::native_runner) fn keys_of(
        &self,
        slot: u8,
    ) -> Vec<(u8, Sound, bool, KeyOrigin, u64)> {
        self.keys_on(slot)
            .map(|key| {
                (
                    key.pitch,
                    key.sound.clone(),
                    key.holds,
                    key.trace.origin,
                    key.pressed,
                )
            })
            .collect()
    }

    pub(in crate::native_runner) fn held_count(&self) -> usize {
        (0..self.keys.len())
            .map(|slot| self.held(slot as u8).len())
            .sum()
    }
}
