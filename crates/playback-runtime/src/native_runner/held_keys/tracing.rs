//! For tests: what the held keys can tell about themselves. Every press as it was struck, where
//! each key's On came from, and which keys are held by design: a press that waited for a Delay,
//! Retrig or Arp step while an Off of its key played lands after that Off, so its key stays held
//! until the key's next Off, Panic or Stop.

use super::{HeldKey, HeldKeys, KeyEvent, KeyPress, RoutedMusicalEvents, Sound};
use std::collections::BTreeMap;

/// The layer whose Link routed a key's On, and its tile or, on a scan, its lane.
pub(in crate::native_runner) type KeyOrigin = (Option<usize>, Option<u8>);

/// A press as its key, (slot, pitch, pad), and what it sounds.
pub(in crate::native_runner) type StruckKey = (Key, Sound);

/// A key as (slot, pitch, pad).
type Key = (u8, u8, Option<u8>);

/// What the held keys record for tests.
#[derive(Clone, Debug, Default)]
pub(in crate::native_runner) struct Trace {
    /// Every press since tests last took them.
    pub(in crate::native_runner) struck: Vec<StruckKey>,
    /// Releases played so far; a press starting to wait takes the count.
    pub(in crate::native_runner) releases: u64,
    /// When each key, (slot, pitch, pad), was last released from each origin, in releases played
    /// so far.
    released: BTreeMap<(Key, KeyOrigin), u64>,
}

/// What a held key records for tests.
#[derive(Clone, Copy, Debug)]
pub(super) struct KeyTrace {
    origin: KeyOrigin,
    by_design: bool,
}

/// Stamps each press in `keys` that is no Arp turn, as it starts to wait, with the `releases`
/// played so far.
pub(in crate::native_runner) fn stamp_waiting(keys: &mut [KeyEvent], releases: u64) {
    for event in keys {
        if let KeyEvent::Press(press) = event {
            press.queued_at.get_or_insert(releases);
        }
    }
}

/// Marks Arp turns as never held by design: the release of a tile drops its turns that would
/// land with or after it, and a pitched turn plays its Arp Length.
pub(in crate::native_runner) fn arp_turns(mut turns: Vec<(u16, KeyPress)>) -> Vec<(u16, KeyPress)> {
    for (_, press) in &mut turns {
        press.queued_at = Some(u64::MAX);
    }
    turns
}

/// Names `layer` as the one whose Link routed each press in `routed`.
pub(in crate::native_runner) fn tag_layer(
    mut routed: RoutedMusicalEvents,
    layer: usize,
) -> RoutedMusicalEvents {
    for event in &mut routed.keys {
        match event {
            KeyEvent::Press(press) => press.layer = Some(layer),
            KeyEvent::Release { origin, .. } => origin.0 = Some(layer),
            _ => {}
        }
    }
    routed
}

impl HeldKeys {
    /// Records `press` as struck, and what its key will record.
    pub(super) fn trace_strike(&mut self, press: &KeyPress) -> KeyTrace {
        let key = (press.slot, press.pitch, press.sound.pad());
        self.trace.struck.push((key, press.sound.clone()));
        let origin = (press.layer, press.origin);
        // Only an Off from the press's own tile or lane, played while it waited.
        let by_design = press.queued_at.is_some_and(|queued| {
            self.trace
                .released
                .iter()
                .any(|(((slot, pitch, pad), from), at)| {
                    (*slot, *pitch) == (press.slot, press.pitch)
                        && pad.is_none_or(|pad| press.sound.pad() == Some(pad))
                        && *from == origin
                        && *at > queued
                })
        });
        KeyTrace { origin, by_design }
    }

    /// Counts `event` if it is a release, and remembers when its key was released from its
    /// origin.
    pub(super) fn trace_release(&mut self, event: &KeyEvent) {
        let KeyEvent::Release {
            slot,
            pitch,
            pad,
            origin,
        } = *event
        else {
            return;
        };
        self.trace.releases += 1;
        let at = self.trace.releases;
        self.trace.released.insert(((slot, pitch, pad), origin), at);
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
