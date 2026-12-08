use super::audio_restart_persistence::press;
use super::in_place_menu_rows::runner_with_instrument;
use super::*;
use crate::oled_frame::{
    presentation_input_from_snapshot, render_oled_frame, OledPresentationInput,
    OledPresentationMetrics,
};
use std::time::{Duration, Instant};

fn browser_on_pad(start: Instant) -> NativeRunner {
    let mut runner = runner_with_instrument("sampler");
    runner.skip_startup_splash();
    runner.display.transients.set_test_now(start);
    assert!(runner.menu.focus_item_key("sample.choose:0:0"));
    press(&mut runner);
    runner
        .send(HostMessage::RuntimeResult {
            result: RuntimeStoreResult::SampleListResult {
                instrument_slot: 0,
                sample_slot: 0,
                dir: String::new(),
                entries: ["hat.wav", "pad.wav"]
                    .map(|name| SampleEntry {
                        name: name.into(),
                        path: name.into(),
                        is_dir: false,
                    })
                    .into(),
            },
        })
        .unwrap();
    assert!(runner.menu.focus_item_key("sample.pick.0.0.pad.wav"));
    runner
}

fn preview_started(runner: &mut NativeRunner, path: &str, duration_ms: u64) {
    runner
        .send(HostMessage::RuntimeResult {
            result: RuntimeStoreResult::SamplePreviewStarted {
                path: path.into(),
                duration_ms,
            },
        })
        .unwrap();
}

/// The typed scene and its JSON snapshot carry the same input; returns the typed one.
fn presentation(runner: &NativeRunner) -> OledPresentationInput {
    let metrics = OledPresentationMetrics::from_status(Some(0.5), true);
    let scene = runner.capture_presentation_scene(false).unwrap();
    let typed = scene.oled_presentation_input(metrics.clone(), None);
    let json = runner
        .capture_presentation_scene(false)
        .unwrap()
        .into_snapshot();
    let legacy = presentation_input_from_snapshot(&json, metrics)
        .unwrap()
        .unwrap();
    assert_eq!(typed, legacy);
    assert_eq!(render_oled_frame(&typed), render_oled_frame(&legacy));
    typed
}

fn selected_row_previews(runner: &NativeRunner) -> bool {
    let input = presentation(runner);
    let row = input.selected_row.unwrap();
    input.display.rows[row].as_ref().unwrap().preview
}

#[test]
fn the_preview_mark_shows_while_the_selected_file_sounds_not_while_play_is_pressed() {
    let start = Instant::now();
    let mut runner = browser_on_pad(start);

    let messages = device_input(&mut runner, json!({ "type": "button_s", "pressed": true }));
    assert!(messages.iter().any(|message| matches!(
        message,
        RunnerMessage::PlatformEffects { effects } if effects.iter().any(|effect| matches!(
            effect,
            RuntimePlatformEffect::AudioCommand {
                command: RuntimeAudioCommand::SamplePreview { path, .. }
            } if path == "pad.wav"
        ))
    )));
    assert!(!selected_row_previews(&runner));

    preview_started(&mut runner, "pad.wav", 800);
    assert!(selected_row_previews(&runner));
    let json = runner
        .capture_presentation_scene(false)
        .unwrap()
        .into_snapshot();
    let row = json["selectedRow"].as_u64().unwrap() as usize;
    assert_eq!(json["display"]["rows"][row]["preview"], true);

    assert!(runner.menu.focus_item_key("sample.pick.0.0.hat.wav"));
    assert!(!selected_row_previews(&runner));
    assert!(runner.menu.focus_item_key("sample.pick.0.0.pad.wav"));
    assert!(selected_row_previews(&runner));

    let end = start + Duration::from_millis(800);
    runner
        .display
        .transients
        .set_test_now(end - Duration::from_millis(1));
    assert!(selected_row_previews(&runner));
    runner.display.transients.set_test_now(end);
    assert!(!selected_row_previews(&runner));
}

#[test]
fn the_preview_end_is_a_scene_deadline_not_a_stopped_snapshot_deadline() {
    let start = Instant::now();
    let mut runner = browser_on_pad(start);
    preview_started(&mut runner, "pad.wav", 300);
    let end = start + Duration::from_millis(300);

    assert_eq!(
        runner.display.transients.next_deadline(Some(start)),
        Some(end)
    );
    assert!(runner
        .next_display_state_deadline_after(Some(start))
        .is_none_or(|deadline| deadline > end));

    runner.display.transients.set_test_now(end);
    assert!(runner.pending_display_scene_generation().is_some());
    assert!(!selected_row_previews(&runner));
}

#[test]
fn panic_and_a_patch_load_end_the_preview_mark_with_the_preview() {
    for load in [false, true] {
        let start = Instant::now();
        let mut runner = browser_on_pad(start);
        preview_started(&mut runner, "pad.wav", 5_000);
        assert!(selected_row_previews(&runner));

        if load {
            let patch = runner.patch_payload().unwrap();
            runner.apply_patch_payload_preserving_device(patch).unwrap();
        } else {
            let panic = crate::native_menu::PlatformAction::MidiPanic;
            runner
                .execute_confirmed_action(NativeMenuAction::PlatformEffect(panic))
                .unwrap();
        }
        let sounding = runner.display.transients.sounding_sample_preview(start);
        assert_eq!(sounding, None, "load: {load}");
    }
}

/// An audio thread failure, which the runtime recovers from by stopping and silencing the
/// internal audio, ends the preview with the rest of the sound, and its mark with it.
#[test]
fn a_stop_and_silence_recovery_ends_the_preview_mark_with_the_preview() {
    let start = Instant::now();
    let mut runner = browser_on_pad(start);
    preview_started(&mut runner, "pad.wav", 5_000);
    let mut runtime = crate::PlaybackRuntime::new(crate::RuntimeConfig::default());
    let mut host = crate::tests::support::FakeHost::default();
    let failure = crate::RuntimeErrorFacts::new(
        crate::RuntimeErrorDomain::Audio,
        crate::RuntimeErrorCode::AudioThreadFailed,
        crate::RuntimeOperation::AudioThread,
        None,
    );
    runtime
        .recover_from_facts(failure, &mut runner, &mut host)
        .unwrap();
    assert_ne!(host.silence_calls, 0);
    let sounding = runner.display.transients.sounding_sample_preview(start);
    assert_eq!(sounding, None);
}

/// A USB SD2 transfer start whose host fails to silence the internal audio latches that
/// failure and answers the start as failed after the silence, with its request id, so the
/// transfer screen closes and the mark ends.
#[test]
fn a_usb_sd2_transfer_start_whose_silence_fails_closes_the_screen_and_ends_the_mark() {
    let start = Instant::now();
    let mut runner = browser_on_pad(start);
    preview_started(&mut runner, "pad.wav", 5_000);
    let mut runtime = crate::PlaybackRuntime::new(crate::RuntimeConfig::default());
    let mut host = crate::tests::support::FakeHost {
        fail_internal_silence: true,
        ..crate::tests::support::FakeHost::default()
    };
    let transfer = crate::native_menu::PlatformAction::UsbSdTransferStart;
    let effect = runner
        .execute_confirmed_action(NativeMenuAction::PlatformEffect(transfer))
        .unwrap()
        .unwrap();
    let effects = vec![RunnerMessage::PlatformEffects {
        effects: vec![effect],
    }];
    runtime
        .dispatch_runner_messages(effects, &mut runner, &mut host)
        .unwrap();
    assert_eq!(host.silence_calls, 1);
    assert!(!runtime.latched_errors().is_empty());
    assert!(runner.display.usb_sd_transfer_modal.is_none());
    let sounding = runner.display.transients.sounding_sample_preview(start);
    assert_eq!(sounding, None);
}

/// A USB SD2 transfer start the Pi host takes silences the internal audio before its job runs,
/// so its answer ends the preview mark: the transfer's status, or a failure of its job or of
/// queuing it, which closes the transfer screen. A start a host refuses, the Pi behind a gate
/// as unavailable or the desktop as unsupported, silences nothing: the screen closes for the
/// refusal's message and the preview and its mark play on. A failure of another request leaves
/// both alone.
#[test]
fn a_usb_sd2_transfer_start_the_host_takes_ends_the_preview_mark() {
    let start = crate::RuntimePlatformRequest::new(
        RuntimePlatformEffect::UsbSdTransferStart,
        "sd2-start".into(),
        None,
    );
    let refused = crate::RuntimeErrorFacts::new(
        crate::RuntimeErrorDomain::Runtime,
        crate::RuntimeErrorCode::Unavailable,
        crate::RuntimeOperation::RuntimeDispatch,
        Some("USB SD2 transfer blocked while recording is active".into()),
    )
    .with_identity(Some(start.request_id.clone()), start.revision);
    let other =
        crate::RuntimePlatformRequest::new(RuntimePlatformEffect::Reboot, "reboot".into(), None);
    let failure = |error| RuntimeStoreResult::RuntimeFailure { error };
    let outcomes = [
        (
            RuntimeStoreResult::UsbSdTransferStatus {
                message: "USB SD2 transfer active".into(),
            }
            .with_identity(start.request_id.clone(), start.revision),
            None,
            true,
        ),
        (
            failure(start.failure_facts("USB SD2 transfer storage-start failed".into())),
            None,
            false,
        ),
        (failure(refused), Some("pad.wav"), false),
        (
            failure(start.unsupported_facts("USB SD2 transfer is Pi-only".into())),
            Some("pad.wav"),
            false,
        ),
        (
            failure(other.failure_facts("reboot failed".into())),
            Some("pad.wav"),
            true,
        ),
    ];
    for (outcome, expected, transfer_shown) in outcomes {
        let begin = Instant::now();
        let mut runner = browser_on_pad(begin);
        preview_started(&mut runner, "pad.wav", 5_000);
        let transfer = crate::native_menu::PlatformAction::UsbSdTransferStart;
        runner
            .execute_confirmed_action(NativeMenuAction::PlatformEffect(transfer))
            .unwrap();
        <NativeRunner as crate::CoreRunner>::register_platform_request(&mut runner, &start);
        runner
            .send(HostMessage::RuntimeResult { result: outcome })
            .unwrap();
        let sounding = runner.display.transients.sounding_sample_preview(begin);
        assert_eq!(sounding, expected);
        let shown = runner.display.usb_sd_transfer_modal.is_some();
        assert_eq!(shown, transfer_shown, "{expected:?}");
    }
}

/// A transfer Stop silences nothing, and its screen closed when it was sent, so its answer
/// leaves both a newer transfer screen and a preview still playing alone.
#[test]
fn a_usb_sd2_transfer_stop_answer_keeps_a_newer_screen_and_the_preview_mark() {
    let begin = Instant::now();
    let mut runner = browser_on_pad(begin);
    preview_started(&mut runner, "pad.wav", 5_000);
    let stopped = RuntimeStoreResult::UsbSdTransferStatus {
        message: "USB SD2 transfer stopped".into(),
    }
    .with_identity("sd2-stop".into(), None);
    runner
        .send(HostMessage::RuntimeResult {
            result: stopped.clone(),
        })
        .unwrap();
    let sounding = runner.display.transients.sounding_sample_preview(begin);
    assert_eq!(sounding, Some("pad.wav"));

    let transfer = crate::native_menu::PlatformAction::UsbSdTransferStart;
    runner
        .execute_confirmed_action(NativeMenuAction::PlatformEffect(transfer))
        .unwrap();
    runner
        .send(HostMessage::RuntimeResult { result: stopped })
        .unwrap();
    assert!(runner.display.usb_sd_transfer_modal.is_some());
}

/// A transfer start whose job fails after the player closed its screen still silenced the
/// audio, so its failure ends the preview mark.
#[test]
fn a_usb_sd2_transfer_start_failing_after_its_screen_closed_ends_the_preview_mark() {
    let start = crate::RuntimePlatformRequest::new(
        RuntimePlatformEffect::UsbSdTransferStart,
        "sd2-start".into(),
        None,
    );
    let begin = Instant::now();
    let mut runner = browser_on_pad(begin);
    preview_started(&mut runner, "pad.wav", 5_000);
    let transfer = crate::native_menu::PlatformAction::UsbSdTransferStart;
    runner
        .execute_confirmed_action(NativeMenuAction::PlatformEffect(transfer))
        .unwrap();
    <NativeRunner as crate::CoreRunner>::register_platform_request(&mut runner, &start);
    device_input(&mut runner, json!({ "type": "button_a", "pressed": true }));
    assert!(runner.display.usb_sd_transfer_modal.is_none());

    let error = start.failure_facts("USB SD2 transfer storage-start failed".into());
    runner
        .send(HostMessage::RuntimeResult {
            result: RuntimeStoreResult::RuntimeFailure { error },
        })
        .unwrap();
    let sounding = runner.display.transients.sounding_sample_preview(begin);
    assert_eq!(sounding, None);
}

fn sd2_start(id: &str) -> crate::RuntimePlatformRequest {
    crate::RuntimePlatformRequest::new(RuntimePlatformEffect::UsbSdTransferStart, id.into(), None)
}

fn send_sd2_start(runner: &mut NativeRunner, request: &crate::RuntimePlatformRequest) {
    let transfer = crate::native_menu::PlatformAction::UsbSdTransferStart;
    runner
        .execute_confirmed_action(NativeMenuAction::PlatformEffect(transfer))
        .unwrap();
    <NativeRunner as crate::CoreRunner>::register_platform_request(runner, request);
}

fn sd2_started(request: &crate::RuntimePlatformRequest) -> RuntimeStoreResult {
    RuntimeStoreResult::UsbSdTransferStatus {
        message: "USB SD2 transfer active".into(),
    }
    .with_identity(request.request_id.clone(), request.revision)
}

/// The host silenced an earlier start before a preview requested after it plays, so that
/// start's late answer leaves the newer preview's mark alone.
#[test]
fn a_late_usb_sd2_transfer_start_answer_keeps_a_newer_preview_mark() {
    let begin = Instant::now();
    let mut runner = browser_on_pad(begin);
    let mut runtime = crate::PlaybackRuntime::new(crate::RuntimeConfig::default());
    let mut host = crate::tests::support::FakeHost::default();
    let transfer = crate::native_menu::PlatformAction::UsbSdTransferStart;
    let effect = runner
        .execute_confirmed_action(NativeMenuAction::PlatformEffect(transfer))
        .unwrap()
        .unwrap();
    let effects = vec![RunnerMessage::PlatformEffects {
        effects: vec![effect],
    }];
    runtime
        .dispatch_runner_messages(effects, &mut runner, &mut host)
        .unwrap();
    let start = runner.display.usb_sd_transfer_starts[0].clone();
    device_input(&mut runner, json!({ "type": "button_a", "pressed": true }));
    let play = device_input(&mut runner, json!({ "type": "button_s", "pressed": true }));
    runtime
        .dispatch_runner_messages(play, &mut runner, &mut host)
        .unwrap();
    preview_started(&mut runner, "pad.wav", 5_000);

    let answer = RuntimeStoreResult::UsbSdTransferStatus {
        message: "USB SD2 transfer active".into(),
    };
    runner
        .send(HostMessage::RuntimeResult {
            result: answer.with_identity(start, None),
        })
        .unwrap();
    let sounding = runner.display.transients.sounding_sample_preview(begin);
    assert_eq!(sounding, Some("pad.wav"));
}

/// A second start the host refuses leaves the first one waiting, so the first one's answer
/// still ends the mark of the preview its silence cut.
#[test]
fn a_refused_second_usb_sd2_transfer_start_keeps_the_first_one_waiting() {
    let begin = Instant::now();
    let mut runner = browser_on_pad(begin);
    preview_started(&mut runner, "pad.wav", 5_000);
    let first = sd2_start("sd2-first");
    send_sd2_start(&mut runner, &first);
    device_input(&mut runner, json!({ "type": "button_a", "pressed": true }));
    let second = sd2_start("sd2-second");
    send_sd2_start(&mut runner, &second);
    let refused = second.unsupported_facts("USB SD2 transfer is Pi-only".into());
    runner
        .send(HostMessage::RuntimeResult {
            result: RuntimeStoreResult::RuntimeFailure { error: refused },
        })
        .unwrap();
    assert!(runner.display.usb_sd_transfer_modal.is_none());
    let sounding = runner.display.transients.sounding_sample_preview(begin);
    assert_eq!(sounding, Some("pad.wav"));

    runner
        .send(HostMessage::RuntimeResult {
            result: sd2_started(&first),
        })
        .unwrap();
    let sounding = runner.display.transients.sounding_sample_preview(begin);
    assert_eq!(sounding, None);
}

#[test]
fn the_preview_and_its_mark_play_on_through_pause() {
    let start = Instant::now();
    let mut runner = browser_on_pad(start);
    runner.transport.transport = RuntimeTransportState::Playing;
    preview_started(&mut runner, "pad.wav", 5_000);
    runner.transport.transport = RuntimeTransportState::Paused;
    runner.messages_with_snapshot().unwrap();
    assert!(selected_row_previews(&runner));
}

/// Stop, from Fn + Play in the browser or from the host, silences the internal audio, which ends
/// the preview, and its mark with it.
#[test]
fn stop_silences_the_preview_and_ends_its_mark() {
    for fn_stop in [true, false] {
        let start = Instant::now();
        let mut runner = browser_on_pad(start);
        runner.transport.transport = RuntimeTransportState::Playing;
        preview_started(&mut runner, "pad.wav", 5_000);
        let messages = if fn_stop {
            runner.display.ui.fn_held = true;
            device_input(&mut runner, json!({ "type": "button_s", "pressed": true }))
        } else {
            runner.send(HostMessage::TransportStop).unwrap()
        };
        assert!(
            messages.contains(&RunnerMessage::SilenceInternalAudio),
            "{fn_stop}"
        );
        assert!(!selected_row_previews(&runner), "{fn_stop}");
    }
}
