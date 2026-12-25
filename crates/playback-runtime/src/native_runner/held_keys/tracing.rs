//! For tests: what the held keys can tell about themselves. Every press as it was struck, and
//! where each key's On came from.

use super::{HeldKey, HeldKeys, KeyEvent, KeyPress, RoutedMusicalEvents, Sound};

/// The layer whose Link routed a key's On, and its tile or, on a scan, its lane.
pub(in crate::native_runner) type KeyOrigin = (Option<usize>, Option<u8>);

/// A press as its key, (slot, pitch, pad voice), and what it sounds.
pub(in crate::native_runner) type StruckKey = (Key, Sound);

/// A key as (slot, pitch, pad voice).
type Key = (u8, u8, Option<u8>);

/// What the held keys record for tests.
#[derive(Clone, Debug, Default)]
pub(in crate::native_runner) struct Trace {
    /// Every press since tests last took them.
    pub(in crate::native_runner) struck: Vec<StruckKey>,
}

/// What a held key records for tests.
#[derive(Clone, Copy, Debug)]
pub(super) struct KeyTrace {
    origin: KeyOrigin,
    live: bool,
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

/// Marks each press in `routed` as pressed live.
pub(in crate::native_runner) fn tag_live(mut routed: RoutedMusicalEvents) -> RoutedMusicalEvents {
    for event in &mut routed.keys {
        if let KeyEvent::Press(press) = event {
            press.live = true;
        }
    }
    routed
}

impl HeldKeys {
    /// Records `press` as struck, and what its key will record.
    pub(super) fn trace_strike(&mut self, press: &KeyPress) -> KeyTrace {
        let key = (press.slot, press.pitch, press.sound.pad_voice());
        self.trace.struck.push((key, press.sound.clone()));
        KeyTrace {
            origin: (press.layer, press.origin),
            live: press.live,
        }
    }

    fn keys_on(&self, slot: u8) -> impl Iterator<Item = &HeldKey> {
        self.keys
            .get(usize::from(slot))
            .into_iter()
            .flatten()
            .flatten()
    }

    /// The pitches of the keys `slot` holds down: only a release ends them.
    pub(in crate::native_runner) fn held(&self, slot: u8) -> Vec<u8> {
        self.keys_on(slot)
            .filter(|key| key.holds)
            .map(|key| key.pitch)
            .collect()
    }

    /// Every key `slot` remembers: its pitch, what it sounds, whether it is held down, where its
    /// On came from, when it was last struck, in presses counted so far, and whether live.
    pub(in crate::native_runner) fn keys_of(
        &self,
        slot: u8,
    ) -> Vec<(u8, Sound, bool, KeyOrigin, u64, bool)> {
        self.keys_on(slot)
            .map(|key| {
                (
                    key.pitch,
                    key.sound.clone(),
                    key.holds,
                    key.trace.origin,
                    key.pressed,
                    key.trace.live,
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
