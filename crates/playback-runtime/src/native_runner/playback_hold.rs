use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use super::NativeRunner;

impl NativeRunner {
    /// The host sets this flag while it runs a job that needs the transport stopped, such as an
    /// export; every way to start the transport is refused with a toast until it clears.
    pub fn set_playback_hold(&mut self, hold: Arc<AtomicBool>) {
        self.playback_hold = hold;
    }

    pub(super) fn playback_start_refused(&mut self) -> bool {
        let held = self.playback_hold.load(Ordering::Acquire);
        if held {
            self.show_toast("Backup running...");
        }
        held
    }
}
