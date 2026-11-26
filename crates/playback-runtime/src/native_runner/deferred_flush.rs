use std::time::Instant;

use super::NativeRunner;

pub const EXIT_FLUSH_PASSES: usize = 8;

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
        if self.menu_work_pending() {
            eprintln!(
                "exit left deferred menu work unapplied: {}",
                self.pending_menu_work_label()
            );
        }
        Ok(messages)
    }

    /// Whether a deferred menu apply, the Factory build or an autosave payload is still waiting.
    /// An apply can schedule an autosave and another apply can wait behind it, so a caller that
    /// must leave nothing behind repeats `make_deferred_work_due_now` until this is false.
    pub fn deferred_work_pending(&self) -> bool {
        self.menu_work_pending() || self.pending.pending_autosave_payload_due_at.is_some()
    }

    /// Names the waiting menu work for a log line.
    pub fn pending_menu_work_label(&self) -> String {
        let mut names = Vec::new();
        if self.pending.factory_load_due_at.is_some() {
            names.push("Factory load".to_string());
        }
        if let Some(pending) = &self.pending.pending_menu_apply {
            names.push(pending.key.clone());
        }
        names.join(", ")
    }

    /// Whether a deferred menu apply or the Factory build is still waiting.
    pub fn menu_work_pending(&self) -> bool {
        self.pending.pending_menu_apply.is_some() || self.pending.factory_load_due_at.is_some()
    }

    pub fn make_deferred_work_due_now(&mut self) {
        if let Some(pending) = &mut self.pending.pending_menu_apply {
            pending.due_at = Instant::now();
        }
        if self.pending.factory_load_due_at.is_some() {
            self.pending.factory_load_due_at = Some(Instant::now());
        }
        if self.pending.pending_autosave_payload_due_at.is_some() {
            self.pending.pending_autosave_payload_due_at = Some(Instant::now());
        }
    }
}
