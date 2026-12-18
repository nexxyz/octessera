use std::time::{Duration, Instant};

/// Cherry MX switches bounce for at most 5 ms, so a key's first edge counts at once and the key
/// ignores further changes for this long.
pub(super) const NEOKEY_LOCKOUT: Duration = Duration::from_millis(5);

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

    /// A key that changed again inside its lockout may get no further interrupt, so the caller
    /// scans once more after the lockout to pick up where it settled.
    pub(super) fn settling(&self) -> bool {
        self.waiting.contains(&true)
    }
}
