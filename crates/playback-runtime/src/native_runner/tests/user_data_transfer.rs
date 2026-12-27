use super::*;

fn ready_result() -> RuntimeStoreResult {
    transfer_result(RuntimeUserDataTransferPhase::Ready)
}

fn transfer_result(phase: RuntimeUserDataTransferPhase) -> RuntimeStoreResult {
    RuntimeStoreResult::UserDataTransferStatus {
        status: RuntimeUserDataTransferStatus {
            phase,
            url: Some("http://192.168.42.1:8081".into()),
            code: Some("Ab2Cd3Ef4H".into()),
            expires_in_seconds: Some(900),
        },
    }
    .with_identity("transfer-1".into(), Some(1))
}

fn send_main(runner: &mut NativeRunner, input: Value) -> Vec<RunnerMessage> {
    device_input(runner, input)
}

#[test]
pub(crate) fn backup_restore_menu_action_is_direct_and_emits_open_effect() {
    let mut runner = NativeRunner::new(NativeRunnerConfig {
        jack_audio_required: true,
        ..NativeRunnerConfig::default()
    })
    .unwrap();
    assert!(runner.menu.focus_item_key("system.backupRestore"));
    let messages = send_main(
        &mut runner,
        json!({ "type": "encoder_press", "id": "main" }),
    );
    assert!(runner.display.confirm_dialog.is_none());
    assert!(messages.iter().any(|message| {
        matches!(message, RunnerMessage::PlatformEffects { effects }
            if effects == &[RuntimePlatformEffect::UserDataTransferOpen])
    }));
}

#[test]
pub(crate) fn ready_transfer_card_has_semantic_lines_and_bounded_oled_frame() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.apply_store_result(ready_result()).unwrap();
    let messages = runner.messages_with_snapshot().unwrap();
    let snapshot = snapshot_from(&messages);
    assert_eq!(snapshot["display"]["title"], "Backup / Restore");
    assert_eq!(snapshot["display"]["bodyLayout"], "card");
    assert_eq!(
        snapshot["display"]["lines"],
        json!([
            "From your computer:",
            "IP 192.168.42.1",
            "PORT 8081",
            "CODE Ab2Cd3Ef4H",
            "Ends in 15 min",
            "Stop service"
        ])
    );
    assert_eq!(snapshot["selectedRow"], 5);
    assert!(snapshot["display"]["scrollOffset"].is_null());
    let input = crate::oled_frame::presentation_input_from_snapshot(
        &snapshot,
        crate::oled_frame::OledPresentationMetrics::default(),
    )
    .unwrap()
    .unwrap();
    let pixels = crate::oled_frame::render_oled_frame(&input);
    assert_eq!(pixels.len(), 128 * 128 * 2);
    assert!(pixels.iter().any(|pixel| *pixel != 0));
}

#[test]
pub(crate) fn back_hides_ready_transfer_card_while_stop_closes_it() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.apply_store_result(ready_result()).unwrap();
    let hidden = send_main(&mut runner, json!({ "type": "button_a", "pressed": true }));
    assert_eq!(
        snapshot_from(&hidden)["display"]["title"],
        runner.active_layer_title()
    );
    assert!(!runner.display.user_data_transfer.as_ref().unwrap().visible);

    runner.apply_store_result(ready_result()).unwrap();
    let closed = send_main(
        &mut runner,
        json!({ "type": "encoder_press", "id": "main" }),
    );
    assert!(closed.iter().any(|message| {
        matches!(message, RunnerMessage::PlatformEffects { effects }
            if effects == &[RuntimePlatformEffect::UserDataTransferClose])
    }));
    assert!(runner.display.user_data_transfer.is_none());
}

#[test]
fn an_uploaded_backup_shows_its_question_even_on_a_hidden_card_and_keeps_the_service() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.apply_store_result(ready_result()).unwrap();
    send_main(&mut runner, json!({ "type": "button_a", "pressed": true }));
    assert!(!runner.display.user_data_transfer.as_ref().unwrap().visible);

    runner
        .apply_store_result(transfer_result(
            RuntimeUserDataTransferPhase::ConfirmRestore,
        ))
        .unwrap();
    let snapshot = snapshot_from(&runner.messages_with_snapshot().unwrap());
    assert_eq!(snapshot["display"]["title"], "Restore backup?");
    assert_eq!(
        snapshot["display"]["lines"],
        json!([
            "Replaces the",
            "music on here.",
            "Main: Restore",
            "Back: Cancel"
        ])
    );
    assert!(snapshot["selectedRow"].is_null());
    for input in [
        json!({ "type": "encoder_press", "id": "main" }),
        json!({ "type": "button_a", "pressed": true }),
    ] {
        let messages = send_main(&mut runner, input);
        assert!(!messages
            .iter()
            .any(|message| matches!(message, RunnerMessage::PlatformEffects { .. })));
        assert_eq!(
            snapshot_from(&messages)["display"]["title"],
            "Restore backup?"
        );
    }

    runner.apply_store_result(ready_result()).unwrap();
    let snapshot = snapshot_from(&runner.messages_with_snapshot().unwrap());
    assert_eq!(snapshot["display"]["title"], "Backup / Restore");
}

#[test]
fn the_restore_question_outranks_an_open_confirmation_dialog_until_it_is_answered() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.apply_store_result(ready_result()).unwrap();
    send_main(&mut runner, json!({ "type": "button_a", "pressed": true }));
    super::in_place_menu_actions::press_key(&mut runner, "system.clearAll");
    assert!(runner.display.confirm_dialog.is_some());

    runner
        .apply_store_result(transfer_result(
            RuntimeUserDataTransferPhase::ConfirmRestore,
        ))
        .unwrap();
    let messages = send_main(
        &mut runner,
        json!({ "type": "encoder_press", "id": "main" }),
    );
    assert_eq!(
        snapshot_from(&messages)["display"]["title"],
        "Restore backup?"
    );
    assert!(runner.display.confirm_dialog.is_some());

    runner.apply_store_result(ready_result()).unwrap();
    assert_ne!(
        snapshot_from(&runner.messages_with_snapshot().unwrap())["display"]["title"],
        "Restore backup?"
    );
    assert!(runner.display.confirm_dialog.is_some());
}

#[test]
fn the_restore_question_wakes_the_screen_keeps_it_awake_and_sits_above_an_error() {
    use std::time::{Duration, Instant};
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.skip_startup_splash();
    runner.apply_store_result(ready_result()).unwrap();
    runner.display.ui.screen_sleep_seconds = 2;
    runner.display.last_interaction_at = Instant::now() - Duration::from_secs(3);
    runner.messages_with_snapshot().unwrap();
    runner.display.oled_splash_until = Some(Instant::now() - Duration::from_millis(1));
    let asleep = snapshot_from(&runner.messages_with_snapshot().unwrap());
    assert_eq!(asleep["display"]["off"], true);

    runner
        .apply_store_result(transfer_result(
            RuntimeUserDataTransferPhase::ConfirmRestore,
        ))
        .unwrap();
    runner.display.last_interaction_at = Instant::now() - Duration::from_secs(3);
    let asking = snapshot_from(&runner.messages_with_snapshot().unwrap());
    assert_eq!(asking["display"]["off"], false);
    assert_eq!(asking["display"]["splash"], "");
    assert_eq!(asking["display"]["title"], "Restore backup?");
    runner
        .apply_store_result(RuntimeStoreResult::RuntimeFailure {
            error: crate::RuntimeErrorFacts::new(
                crate::RuntimeErrorDomain::Storage,
                crate::RuntimeErrorCode::OperationFailed,
                crate::RuntimeOperation::StoreSaveDefault,
                Some("No space left on device".into()),
            ),
        })
        .unwrap();
    let asking = snapshot_from(&runner.messages_with_snapshot().unwrap());
    assert_eq!(asking["display"]["title"], "Restore backup?");
    send_main(
        &mut runner,
        json!({ "type": "encoder_press", "id": "main" }),
    );
    assert!(runner.display.runtime_error_presentation.is_some());

    runner.apply_store_result(ready_result()).unwrap();
    let answered = snapshot_from(&runner.messages_with_snapshot().unwrap());
    assert_eq!(answered["display"]["title"], "CAN'T SAVE");
}

#[test]
pub(crate) fn closed_status_clears_and_unsupported_is_dismissible() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.apply_store_result(ready_result()).unwrap();
    runner
        .apply_store_result(RuntimeStoreResult::UserDataTransferStatus {
            status: RuntimeUserDataTransferStatus {
                phase: RuntimeUserDataTransferPhase::Closed,
                url: None,
                code: None,
                expires_in_seconds: None,
            },
        })
        .unwrap();
    assert!(runner.display.user_data_transfer.is_none());

    runner
        .apply_store_result(RuntimeStoreResult::UserDataTransferStatus {
            status: RuntimeUserDataTransferStatus {
                phase: RuntimeUserDataTransferPhase::Unsupported,
                url: None,
                code: None,
                expires_in_seconds: None,
            },
        })
        .unwrap();
    let unsupported = runner.messages_with_snapshot().unwrap();
    assert_eq!(
        snapshot_from(&unsupported)["display"]["lines"],
        json!(["Not supported here", "Use a Pi device", "Close"])
    );
    let dismissed = send_main(&mut runner, json!({ "type": "button_a", "pressed": true }));
    assert_eq!(
        snapshot_from(&dismissed)["display"]["title"],
        runner.active_layer_title()
    );
    assert!(runner.display.user_data_transfer.is_none());
}

#[test]
pub(crate) fn restore_progress_and_runtime_error_keep_priority_over_transfer_card() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.apply_store_result(ready_result()).unwrap();
    runner.apply_user_data_restore_status(
        RuntimeUserDataRestoreStatus {
            phase: RuntimeUserDataRestorePhase::Restoring,
        },
        None,
        None,
    );
    assert_eq!(
        runner.snapshot().unwrap()["display"]["title"],
        "Restoring..."
    );
    runner.display.user_data_restore = None;
    runner.display.runtime_error_presentation = Some(NativeRuntimeErrorPresentation {
        title: "Runtime error".into(),
        lines: vec!["Check device".into()],
    });
    let snapshot = runner.snapshot().unwrap();
    assert_eq!(snapshot["display"]["title"], "Runtime error");
    assert_eq!(snapshot["display"]["bodyLayout"], "rows");
}

#[test]
fn export_status_toasts_over_the_open_transfer_card() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.apply_store_result(ready_result()).unwrap();
    runner
        .apply_store_result(
            RuntimeStoreResult::UserDataExportStatus {
                message: "Export: 2 items skipped".into(),
            }
            .with_identity("transfer-1".into(), Some(1)),
        )
        .unwrap();
    assert_eq!(
        runner.display.toast.as_ref().unwrap().message,
        "Export: 2 items skipped"
    );
    assert!(runner
        .display
        .user_data_transfer
        .as_ref()
        .is_some_and(|transfer| transfer.visible));
}

#[test]
fn an_export_request_asks_to_stop_playback_and_the_board_takes_the_answer() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.apply_store_result(ready_result()).unwrap();

    runner
        .apply_store_result(transfer_result(RuntimeUserDataTransferPhase::ConfirmExport))
        .unwrap();

    let snapshot = snapshot_from(&runner.messages_with_snapshot().unwrap());
    assert_eq!(snapshot["display"]["title"], "Export backup?");
    assert_eq!(
        snapshot["display"]["lines"],
        json!([
            "Stop playback",
            "and export?",
            "Main: Confirm",
            "Back: Cancel"
        ])
    );
    for input in [
        json!({ "type": "encoder_press", "id": "main" }),
        json!({ "type": "button_a", "pressed": true }),
    ] {
        let messages = send_main(&mut runner, input);
        assert!(!messages
            .iter()
            .any(|message| matches!(message, RunnerMessage::PlatformEffects { .. })));
        assert_eq!(
            snapshot_from(&messages)["display"]["title"],
            "Export backup?"
        );
    }

    runner.apply_store_result(ready_result()).unwrap();
    assert_eq!(
        snapshot_from(&runner.messages_with_snapshot().unwrap())["display"]["title"],
        "Backup / Restore"
    );
}

#[test]
fn the_restore_question_says_it_stops_playback_only_while_playing() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner
        .apply_store_result(transfer_result(
            RuntimeUserDataTransferPhase::ConfirmRestore,
        ))
        .unwrap();
    runner.transport.transport = RuntimeTransportState::Playing;

    let playing = snapshot_from(&runner.messages_with_snapshot().unwrap());

    assert_eq!(
        playing["display"]["lines"],
        json!([
            "Stop playback",
            "and restore?",
            "Replaces the music",
            "on here.",
            "Main: Confirm",
            "Back: Cancel"
        ])
    );
}

/// Captures a scene and has the display draw it with the question it carries.
fn draw_scene(runner: &mut NativeRunner) -> Option<RuntimeUserDataTransferPhase> {
    let scene = runner.capture_display_scene().unwrap();
    runner.acknowledge_display_scene(scene.generation(), scene.transfer_question().cloned());
    runner.drawn_transfer_question()
}

#[test]
fn a_press_answers_the_transfer_question_on_the_last_drawn_scene() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner
        .apply_store_result(transfer_result(RuntimeUserDataTransferPhase::ConfirmStop))
        .unwrap();
    assert_eq!(runner.drawn_transfer_question(), None, "nothing drawn yet");
    assert_eq!(
        draw_scene(&mut runner),
        Some(RuntimeUserDataTransferPhase::ConfirmStop)
    );

    runner
        .apply_store_result(transfer_result(
            RuntimeUserDataTransferPhase::ConfirmRestore,
        ))
        .unwrap();
    let restore_scene = runner.capture_display_scene().unwrap();
    assert_eq!(
        runner.drawn_transfer_question(),
        Some(RuntimeUserDataTransferPhase::ConfirmStop),
        "a captured scene the display has not drawn yet does not count"
    );
    runner.acknowledge_display_scene(
        restore_scene.generation(),
        restore_scene.transfer_question().cloned(),
    );
    assert_eq!(
        runner.drawn_transfer_question(),
        Some(RuntimeUserDataTransferPhase::ConfirmRestore)
    );

    runner.apply_store_result(ready_result()).unwrap();
    assert_eq!(draw_scene(&mut runner), None);
}

#[test]
fn an_older_scene_still_in_flight_draws_its_own_question() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner
        .apply_store_result(transfer_result(RuntimeUserDataTransferPhase::ConfirmStop))
        .unwrap();
    let stop_scene = runner.capture_display_scene().unwrap();
    runner
        .apply_store_result(transfer_result(
            RuntimeUserDataTransferPhase::ConfirmRestore,
        ))
        .unwrap();
    runner.display.transients.mark_presentation_due();
    let restore_scene = runner.capture_display_scene().unwrap();
    assert_eq!(
        stop_scene.transfer_question(),
        Some(&RuntimeUserDataTransferPhase::ConfirmStop)
    );
    assert_eq!(
        restore_scene.transfer_question(),
        Some(&RuntimeUserDataTransferPhase::ConfirmRestore)
    );
}

#[test]
fn a_dark_or_splash_scene_carries_no_question() {
    let restore_runner = || {
        let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
        runner.skip_startup_splash();
        runner
            .apply_store_result(transfer_result(
                RuntimeUserDataTransferPhase::ConfirmRestore,
            ))
            .unwrap();
        runner
    };

    let mut shown = restore_runner();
    assert_eq!(
        draw_scene(&mut shown),
        Some(RuntimeUserDataTransferPhase::ConfirmRestore)
    );

    let mut dark = restore_runner();
    dark.test_set_oled_off();
    assert_eq!(draw_scene(&mut dark), None, "a dark OLED");

    let mut splash = restore_runner();
    splash.display.oled_mode = NativeOledMode::Splash;
    splash.display.oled_splash_text = OLED_STARTUP_SPLASH_KEY.into();
    splash.display.oled_splash_until =
        Some(splash.display.transients.now() + Duration::from_secs(5));
    assert_eq!(draw_scene(&mut splash), None, "the startup splash");
}
