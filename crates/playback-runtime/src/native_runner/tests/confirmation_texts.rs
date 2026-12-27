//! Every confirmation shows its whole question above its answers on the OLED.

use super::*;
use crate::native_menu::{
    FactoryLoadKind, HelpBoard, NativeMenuItem, NativeMenuValue, PlatformAction,
};

const PRESET: &str = "Preset 2026-12-27";

fn menu_actions(item: &NativeMenuItem, actions: &mut Vec<NativeMenuAction>) {
    if let NativeMenuValue::Action(action) = &item.value {
        actions.push(action.clone());
    }
    for child in &item.children {
        menu_actions(child, actions);
    }
}

/// Every action the whole menu offers, plus those that only show with a stored file, a running
/// transfer or a found update.
fn every_action(runner: &NativeRunner) -> Vec<NativeMenuAction> {
    let mut actions = Vec::new();
    menu_actions(&runner.menu.root, &mut actions);
    let effects = [
        PlatformAction::PresetSaveAs,
        PlatformAction::PresetSaveCurrent,
        PlatformAction::PresetRenameApply,
        PlatformAction::PresetLoad(PRESET.into()),
        PlatformAction::PresetDelete(PRESET.into()),
        PlatformAction::SavedCopyLoad("recovery".into()),
        PlatformAction::DefaultSave,
        PlatformAction::DefaultLoad,
        PlatformAction::SystemSave,
        PlatformAction::SystemLoad,
        PlatformAction::FactoryLoad,
        PlatformAction::SystemClearAll,
        PlatformAction::SystemFactoryReset,
        PlatformAction::SystemReboot,
        PlatformAction::SystemShutdown,
        PlatformAction::MidiPanic,
        PlatformAction::CpuGuardOff,
        PlatformAction::UsbSdTransferStart,
        PlatformAction::UsbSdTransferStop,
        PlatformAction::SystemHardwareTest,
        PlatformAction::SystemConfigureWifi,
        PlatformAction::MaintenanceHold,
        PlatformAction::SystemUpdateApply,
        PlatformAction::SystemRollback,
        PlatformAction::FactoryInstrumentLoad {
            kind: FactoryLoadKind::SampleKit,
            slot: 7,
            id: "sixteen characters".into(),
        },
    ];
    actions.extend(effects.map(NativeMenuAction::PlatformEffect));
    actions
}

#[test]
fn every_confirmation_shows_its_whole_question_on_the_oled() {
    let mut asked = 0;
    for behavior in platform_core::list_native_behavior_ids() {
        for (dirty, auto_save, board) in [
            (false, false, HelpBoard::Raspberry),
            (true, false, HelpBoard::Raspberry),
            (true, true, HelpBoard::Raspberry),
            (true, true, HelpBoard::Orange),
        ] {
            let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
            select_behavior(&mut runner, behavior);
            runner.display.oled_mode = NativeOledMode::Normal;
            runner.config_dirty = dirty;
            runner.auto_save_default = auto_save;
            runner.menu.help_board = board;
            runner.patch_store.preset_names = vec![PRESET.into(), "Old name".into()];
            runner.patch_store.preset_draft_name = PRESET.into();
            runner.patch_store.preset_rename_source = Some("Old name".into());
            runner.patch_store.current_preset_name = Some(PRESET.into());
            for action in every_action(&runner) {
                let Some(dialog) = runner.confirmation_for_action(&action) else {
                    continue;
                };
                asked += 1;
                let expected = [dialog.lines.clone(), dialog.options.clone()].concat();
                runner.display.confirm_dialog = Some(dialog);
                let shown = runner.snapshot().unwrap()["display"]["lines"].clone();
                assert_eq!(shown, json!(expected), "{action:?}");
                runner.display.confirm_dialog = None;
            }
        }
    }
    assert!(asked > 1000, "{asked}");
}
