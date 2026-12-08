use super::*;

impl NativeRunner {
    /// Empty Patch forgets the loaded preset and loads the empty patch like any other patch,
    /// whose menu rebuild then shows the fresh draft name.
    pub(super) fn clear_patch_state(&mut self) -> Result<(), String> {
        let previous = self.patch_store.clone();
        self.patch_store.current_preset_name = None;
        self.patch_store.preset_rename_source = None;
        self.patch_store.preset_draft_name = fresh_preset_name();
        if let Err(error) = self.apply_patch_payload_preserving_device(empty_patch_document()?) {
            self.patch_store = previous;
            return Err(error);
        }
        self.mark_config_dirty();
        self.show_toast("Cleared all");
        Ok(())
    }
}

/// The empty patch: every layer without a behavior and every instrument slot empty, the rest at
/// its defaults.
pub(super) fn empty_patch_document() -> Result<Value, String> {
    let mut empty = NativeRunner::new_without_system_baseline(NativeRunnerConfig {
        behavior_id: "none".into(),
        ..NativeRunnerConfig::default()
    })?;
    empty.instruments = (0..INSTRUMENT_COUNT)
        .map(NativeInstrumentSlot::reset)
        .collect();
    empty.capture_config_snapshot().into_local_patch_payload()
}
