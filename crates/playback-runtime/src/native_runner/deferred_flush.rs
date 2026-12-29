use std::time::Instant;

use super::NativeRunner;

/// The first pass builds a waiting Factory load, the second saves what that build changed.
const EXIT_FLUSH_PASSES: usize = 2;

impl NativeRunner {
    pub fn flush_pending_deferred_work_now(
        &mut self,
    ) -> Result<Vec<crate::protocol::RunnerMessage>, String> {
        let mut messages = Vec::new();
        for _ in 0..EXIT_FLUSH_PASSES {
            self.make_deferred_work_due_now();
            messages.extend(self.flush_deferred_menu_apply()?);
            if !self.deferred_work_pending() {
                break;
            }
        }
        Ok(messages)
    }

    /// Whether the Factory build or an autosave payload is still waiting. The build can schedule an
    /// autosave, so a caller that must leave nothing behind repeats `make_deferred_work_due_now`
    /// until this is false.
    pub fn deferred_work_pending(&self) -> bool {
        self.pending.factory_load_due_at.is_some()
            || self.pending.pending_autosave_payload_due_at.is_some()
    }

    pub fn make_deferred_work_due_now(&mut self) {
        if self.pending.factory_load_due_at.is_some() {
            self.pending.factory_load_due_at = Some(Instant::now());
        }
        if self.pending.pending_autosave_payload_due_at.is_some() {
            self.pending.pending_autosave_payload_due_at = Some(Instant::now());
        }
    }
}
