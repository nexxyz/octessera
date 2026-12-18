use std::time::{Duration, Instant};

/// Cherry MX switches bounce for at most 5 ms, and MX-compatible clones may bounce a little
/// longer, so a key's first edge counts at once and the key ignores further changes for this long.
pub(super) const NEOKEY_LOCKOUT: Duration = Duration::from_millis(8);

#[derive(Clone, Default)]
pub(super) struct NeoKeyDebouncer {
    stable: [bool; 4],
    changed_at: [Option<Instant>; 4],
    waiting: [bool; 4],
}

impl NeoKeyDebouncer {
    pub(super) fn update(&mut self, sampled: [bool; 4], now: Instant) -> [bool; 4] {
        for (index, pressed) in sampled.into_iter().enumerate() {
            let locked = self.changed_at[index]
                .is_some_and(|changed| now.duration_since(changed) < NEOKEY_LOCKOUT);
            if !locked && pressed != self.stable[index] {
                self.stable[index] = pressed;
                self.changed_at[index] = Some(now);
            }
            self.waiting[index] = locked && pressed != self.stable[index];
        }
        self.stable
    }

    pub(super) fn stable(&self) -> [bool; 4] {
        self.stable
    }

    /// Keys whose two reads disagreed stay settling, so a rescan retries them even when no
    /// further edge raises the interrupt.
    pub(super) fn retry(&mut self, unconfirmed: [bool; 4]) {
        for (waiting, unconfirmed) in self.waiting.iter_mut().zip(unconfirmed) {
            *waiting |= unconfirmed;
        }
    }

    /// A key that changed again inside its lockout may get no further interrupt, so the caller
    /// scans once more after the lockout to pick up where it settled.
    pub(super) fn settling(&self) -> bool {
        self.waiting.contains(&true)
    }
}

/// A key whose level differs from its stable state counts only when an immediate reread agrees,
/// so a one-read glitch on the bus never becomes a press. Returns the confirmed levels and the keys
/// whose reads disagreed.
pub(super) fn confirmed_by_reread(
    sampled: [bool; 4],
    reread: [bool; 4],
    stable: [bool; 4],
) -> ([bool; 4], [bool; 4]) {
    let unconfirmed = std::array::from_fn(|key| sampled[key] != reread[key]);
    let confirmed = std::array::from_fn(|key| {
        if unconfirmed[key] {
            stable[key]
        } else {
            sampled[key]
        }
    });
    (confirmed, unconfirmed)
}
