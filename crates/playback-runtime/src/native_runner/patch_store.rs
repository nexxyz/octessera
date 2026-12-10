use crate::native_menu::PlatformAction;
use std::time::Instant;

/// The patch store as the runner sees it: the saved patch names, the loaded one, the name being
/// drafted or renamed, and when the last rolling backup was saved.
#[derive(Clone, Debug)]
pub(super) struct NativePatchStore {
    pub(super) preset_names: Vec<String>,
    pub(super) current_preset_name: Option<String>,
    pub(super) preset_draft_name: String,
    pub(super) preset_rename_source: Option<String>,
    pub(super) last_backup_save_at: Option<Instant>,
}

impl NativePatchStore {
    pub(super) fn new(preset_names: Vec<String>) -> Self {
        Self {
            preset_names,
            current_preset_name: None,
            preset_draft_name: crate::fresh_preset_name(),
            preset_rename_source: None,
            last_backup_save_at: None,
        }
    }

    /// Whether Save As, or Save over a loaded preset no longer listed, would add a preset past
    /// the most a backup holds; overwriting a listed preset always may.
    pub(super) fn preset_save_past_limit(&self, action: &PlatformAction) -> bool {
        let name = match action {
            PlatformAction::PresetSaveAs => crate::clean_preset_name(&self.preset_draft_name),
            PlatformAction::PresetSaveCurrent => match &self.current_preset_name {
                Some(name) => name.clone(),
                None => return false,
            },
            _ => return false,
        };
        self.preset_names.len() >= crate::USER_DATA_MAX_PRESETS
            && !self.preset_names.contains(&name)
    }
}
