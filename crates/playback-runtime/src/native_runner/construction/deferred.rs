use super::super::*;

impl NativeRunner {
    pub fn flush_deferred_menu_apply(
        &mut self,
    ) -> Result<Vec<crate::protocol::RunnerMessage>, String> {
        let mut messages = self.flush_deferred_menu_apply_at(Instant::now())?;
        self.append_runtime_config_if_changed(&mut messages);
        Ok(messages)
    }

    pub fn poll_deferred_menu_apply_music_first(
        &mut self,
    ) -> Result<Vec<crate::protocol::RunnerMessage>, String> {
        let result = self.with_flag(
            |pending| &mut pending.external_autosave_deferred,
            |runner| runner.flush_deferred_menu_apply_music_first(Instant::now()),
        );
        let mut messages = result?;
        self.append_runtime_config_if_changed(&mut messages);
        Ok(messages)
    }

    pub(in crate::native_runner) fn schedule_deferred_menu_apply(&mut self, key: &str) {
        self.pending.pending_menu_apply = Some(PendingMenuApply {
            due_at: Instant::now() + Duration::from_millis(DEFERRED_MENU_APPLY_MS),
            key: key.into(),
        });
    }

    pub(in crate::native_runner) fn clear_deferred_menu_apply(&mut self) {
        self.pending.pending_menu_apply = None;
    }

    pub(in crate::native_runner) fn mark_config_dirty(&mut self) {
        self.config_revision = self.config_revision.saturating_add(1);
        self.dirty_revision = Some(self.config_revision);
        self.config_dirty = true;
    }

    /// Whether the patch has had no edit since `revision`: a System edit moves the shared config
    /// revision on but leaves the patch, and its saves, as they were.
    pub(in crate::native_runner) fn patch_unchanged_since(&self, revision: u64) -> bool {
        self.dirty_revision.is_none_or(|dirty| dirty <= revision)
    }

    pub(in crate::native_runner) fn mark_config_clean(&mut self) {
        self.config_dirty = false;
        self.dirty_revision = None;
        self.pending.pending_autosave_payload_due_at = None;
    }

    pub fn mark_system_dirty(&mut self) {
        self.config_revision = self.config_revision.saturating_add(1);
        self.pending
            .system_persistence
            .mark_dirty(self.config_revision);
    }

    pub(in crate::native_runner) fn mark_fast_autosave_dirty(&mut self) {
        #[cfg(test)]
        {
            self.fast_autosave_marks = self.fast_autosave_marks.saturating_add(1);
        }
        self.mark_config_dirty();
        let now = Instant::now();
        if self
            .pending
            .pending_autosave_payload_due_at
            .is_none_or(|due_at| due_at <= now)
        {
            self.pending.pending_autosave_payload_due_at = Some(now + Duration::from_millis(150));
        }
        self.pending.autosave_payload_notified_at = None;
    }

    pub(in crate::native_runner) fn flush_deferred_menu_apply_at(
        &mut self,
        now: Instant,
    ) -> Result<Vec<crate::protocol::RunnerMessage>, String> {
        let autosave_due_at = self
            .pending
            .pending_autosave_payload_due_at
            .filter(|due_at| *due_at <= now);
        let external = self.pending.external_autosave_deferred;
        let autosave_due = autosave_due_at.is_some_and(|due_at| {
            !external || self.pending.autosave_payload_notified_at != Some(due_at)
        });
        let menu_due = self.apply_due_menu_key(now)?;
        if !menu_due && !autosave_due {
            return Ok(Vec::new());
        }
        if autosave_due && external {
            self.pending.autosave_payload_notified_at = autosave_due_at;
        } else if autosave_due && self.pending.pending_autosave_payload_due_at == autosave_due_at {
            self.pending.pending_autosave_payload_due_at = None;
        }
        self.messages_with_snapshot()
    }

    pub(in crate::native_runner) fn flush_deferred_menu_apply_music_first(
        &mut self,
        now: Instant,
    ) -> Result<Vec<crate::protocol::RunnerMessage>, String> {
        let autosave_due_at = self
            .pending
            .pending_autosave_payload_due_at
            .filter(|due_at| *due_at <= now);
        let autosave_due = autosave_due_at
            .is_some_and(|due_at| self.pending.autosave_payload_notified_at != Some(due_at));
        let menu_due = self.apply_due_menu_key(now)?;
        if !menu_due && !autosave_due {
            return Ok(Vec::new());
        }
        if autosave_due {
            self.pending.autosave_payload_notified_at = autosave_due_at;
        }
        if menu_due || !self.display_scene_pending() {
            self.display.transients.mark_presentation_due();
        }
        self.messages_without_presentation()
    }

    /// Finishes the edit of row `key` the way Main or Back does: its change applies, a
    /// restart setting asks to save, and a changed System value saves.
    pub(in crate::native_runner) fn finish_menu_edit(&mut self, key: &str) -> Result<(), String> {
        self.apply_menu_key_at_edit_end(key)?;
        self.finish_restart_sensitive_edit(key);
        if !super::super::restart_settings::is_restart_setting(key) {
            self.finish_system_parameter_edit(key);
        }
        Ok(())
    }

    /// Moves the menu to row `key`; a value edit the move leaves finishes as Main or Back
    /// finishes it.
    pub(in crate::native_runner) fn focus_menu_key_finishing_edit(
        &mut self,
        key: &str,
    ) -> Result<(), String> {
        let editing_key = self
            .menu
            .state
            .editing
            .then(|| self.menu.current_key().map(str::to_owned))
            .flatten();
        self.menu.focus_item_key(key);
        match editing_key.filter(|_| !self.menu.state.editing) {
            Some(editing_key) => self.finish_menu_edit(&editing_key),
            None => Ok(()),
        }
    }

    /// Applies an edit still waiting for its time, before its row is drawn again from the settings.
    pub(in crate::native_runner) fn land_pending_menu_key(&mut self) {
        if let Some(pending) = self.pending.pending_menu_apply.take() {
            self.apply_deferred_menu_key_fast(&pending.key);
        }
    }

    /// Ending an edit applies its deferred change now, so the next edit always lands after it.
    pub(in crate::native_runner) fn apply_menu_key_at_edit_end(
        &mut self,
        key: &str,
    ) -> Result<(), String> {
        self.apply_or_schedule_menu_key(key)?;
        if self
            .pending
            .pending_menu_apply
            .as_ref()
            .is_none_or(|pending| pending.key != key)
        {
            return Ok(());
        }
        self.pending.pending_menu_apply = None;
        if !self.apply_deferred_menu_key_fast(key) {
            return Err(format!(
                "unhandled deferred menu edit key `{key}`; add an explicit deferred handler"
            ));
        }
        Ok(())
    }

    pub(in crate::native_runner) fn apply_due_menu_key(
        &mut self,
        now: Instant,
    ) -> Result<bool, String> {
        if self
            .pending
            .factory_load_due_at
            .is_some_and(|due_at| due_at <= now)
        {
            self.pending.factory_load_due_at = None;
            self.catch_up_menu();
            if let Err(error) = self.apply_factory_payload() {
                eprintln!("factory patch load rejected: {error}");
                self.show_toast("Factory load rejected");
            }
            return Ok(true);
        }
        let Some(pending) = self.pending.pending_menu_apply.as_ref() else {
            return Ok(false);
        };
        if pending.due_at > now {
            return Ok(false);
        }
        let key = pending.key.clone();
        self.pending.pending_menu_apply = None;
        self.catch_up_menu();
        if !self.apply_deferred_menu_key_fast(&key) {
            return Err(format!(
                "unhandled deferred menu edit key `{key}`; add an explicit deferred handler"
            ));
        }
        Ok(true)
    }

    pub fn flush_due_persistence_music_first(
        &mut self,
    ) -> Result<Vec<crate::protocol::RunnerMessage>, String> {
        if self
            .pending
            .pending_autosave_payload_due_at
            .is_some_and(|due_at| due_at > Instant::now())
        {
            return Ok(Vec::new());
        }
        let due = self.pending.pending_autosave_payload_due_at.take();
        let (effects, serialization_failed) = self.pending_persistence_effects();
        if serialization_failed {
            return Ok(vec![
                crate::protocol::RunnerMessage::Snapshot {
                    snapshot: self.snapshot()?,
                },
                crate::protocol::RunnerMessage::RuntimeStatus {
                    status: self.status(),
                },
            ]);
        }
        if due.is_some()
            && self.auto_save_default
            && !effects.iter().any(|effect| {
                matches!(
                    effect,
                    crate::protocol::RuntimePlatformEffect::StoreSaveDefault { .. }
                )
            })
        {
            self.pending.pending_autosave_payload_due_at = due;
        }
        Ok(effects
            .into_iter()
            .map(|effect| crate::protocol::RunnerMessage::PlatformEffects {
                effects: vec![effect],
            })
            .collect())
    }
}
