//! For tests: which held keys are held by design. A press that waited for a Delay, Retrig or
//! Arp step while an Off of its key played lands after that Off, so its key stays held until the
//! key's next Off, Panic or Stop.

use super::{HeldKeys, KeyEvent, KeyPress};
use std::sync::atomic::{AtomicU64, Ordering};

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

impl HeldKeys {
    pub(super) fn note_release(&mut self, slot: u8, pitch: u8, pad: Option<u8>) {
        let at = RELEASES.fetch_add(1, Ordering::Relaxed) + 1;
        self.released.insert((slot, pitch, pad), at);
    }

    /// Whether an Off of `press`'s key played while the press waited.
    pub(super) fn lands_after_its_off(&self, press: &KeyPress) -> bool {
        press.queued_at.is_some_and(|queued| {
            self.released.iter().any(|((slot, pitch, pad), at)| {
                (*slot, *pitch) == (press.slot, press.pitch)
                    && pad.is_none_or(|pad| press.sound.pad() == Some(pad))
                    && *at > queued
            })
        })
    }

    /// When each key `slot` holds by design was pressed, in presses counted so far.
    pub(in crate::native_runner) fn by_design(&self, slot: u8) -> Vec<u64> {
        self.keys
            .get(usize::from(slot))
            .into_iter()
            .flatten()
            .flatten()
            .filter(|key| key.by_design)
            .map(|key| key.pressed)
            .collect()
    }
}
