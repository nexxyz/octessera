use super::audio_restart_persistence::{press, turn};
use super::*;
use crate::RuntimePlatformRequest;

fn open_factory_system_dialog(runner: &mut NativeRunner) {
    assert!(runner.menu.focus_item_key("system.factoryReset"));
    press(runner);
    let dialog = runner.display.confirm_dialog.as_ref().unwrap();
    assert_eq!(dialog.title, "Confirm Reset");
    assert!(dialog.lines.len() <= crate::native_runner::OLED_BODY_ROWS - 2);
}

#[test]
fn factory_system_cancel_emits_nothing() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    open_factory_system_dialog(&mut runner);
    let messages = press(&mut runner);
    assert!(effects(&messages).is_empty());
    assert!(runner.display.confirm_dialog.is_none());
}

fn reset_system(mut runner: NativeRunner) -> NativeConfirmDialog {
    open_factory_system_dialog(&mut runner);
    turn(&mut runner, 1);
    let messages = press(&mut runner);
    assert_eq!(
        effects(&messages),
        vec![RuntimePlatformEffect::StoreResetSystem]
    );

    let request = RuntimePlatformRequest::new(
        RuntimePlatformEffect::StoreResetSystem,
        "reset-system".into(),
        None,
    );
    runner.register_platform_request(&request);
    let factory: Value = crate::pi_default_config();
    let system = crate::split_system_patch_documents(&factory)
        .unwrap()
        .system;
    runner
        .send(HostMessage::RuntimeResult {
            result: RuntimeStoreResult::LoadSystemResult {
                payload: Some(system),
            }
            .with_identity(request.request_id, request.revision),
        })
        .unwrap();

    let dialog = runner.display.confirm_dialog.clone().unwrap();
    assert_eq!(dialog.title, "Restart?");
    assert_eq!(dialog.options, vec!["Continue", "Restart now"]);
    dialog
}

#[test]
fn factory_system_confirm_emits_the_reset_and_offers_a_restart_once_it_is_applied() {
    let dialog = reset_system(NativeRunner::new(NativeRunnerConfig::default()).unwrap());
    assert_eq!(dialog.lines, vec!["Settings reset.", "Restart now?"]);
}

#[test]
fn factory_system_reminds_that_a_reset_perf_mode_waits_for_the_restart() {
    let runner = NativeRunner::new(NativeRunnerConfig {
        audio_optimization: AudioOptimization::Capacity,
        audio_optimization_capacity_available: true,
        ..NativeRunnerConfig::default()
    })
    .unwrap();
    let dialog = reset_system(runner);
    assert_eq!(
        dialog.lines,
        vec![
            "Settings reset.",
            "Perf. Mode changes",
            "after a restart.",
            "Restart the app?"
        ]
    );
}

/// A Factory System the host could not write says the settings weren't reset, not that they
/// didn't load.
#[test]
fn a_factory_system_that_fails_says_it_was_not_reset() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    open_factory_system_dialog(&mut runner);
    turn(&mut runner, 1);
    press(&mut runner);
    let request = RuntimePlatformRequest::new(
        RuntimePlatformEffect::StoreResetSystem,
        "reset-system".into(),
        None,
    );
    runner.register_platform_request(&request);

    runner
        .send(HostMessage::RuntimeResult {
            result: request.identified_answer(RuntimeStoreResult::StoreError {
                message: "System reset failed: No space left on device".into(),
            }),
        })
        .unwrap();

    let shown = runner.display.runtime_error_presentation.clone().unwrap();
    assert_eq!(shown.title, "CAN'T RESET");
    assert_eq!(
        shown.lines,
        crate::oled_frame::runtime_error_rows(
            "Settings weren't reset. Check the SD card, then try again.",
            Some("store_load_system")
        )
    );
}
