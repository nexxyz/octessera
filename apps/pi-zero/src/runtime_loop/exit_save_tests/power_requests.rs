//! Reboot, Shutdown and Restart now write the autosave still waiting before the board goes.
use super::*;
use crate::host_power_lifecycle::{power_lifecycle_ends_run, run_ordinary_power_lifecycle};
use crate::power_lifecycle::PowerAction;

/// Presses menu row `key`, turns by `delta` and presses again.
fn press_turn_press(store: &mut EditedStore, key: &str, delta: i32) {
    store.runner.test_focus_menu_item(key).unwrap();
    for input in [
        json!({"type":"encoder_press","id":"main"}),
        json!({"type":"encoder_turn","id":"main","delta":delta}),
        json!({"type":"encoder_press","id":"main"}),
    ] {
        dispatch_runtime_message(
            &mut store.playback,
            &mut store.runner,
            &mut store.adapter,
            HostMessage::DeviceInput {
                input,
                request_snapshot: Some(false),
            },
        )
        .unwrap();
    }
}

/// Runs the power request the runner made and returns the default patch on disk, if any, as the
/// board gets its power command.
fn run_power(store: &mut EditedStore, action: PowerAction) -> Option<Value> {
    let (seesaw_tx, _seesaw_rx) = mpsc::channel();
    let worker = RenderWorker::spawn_for_test(HardwareRenderTargets {
        oled: crate::render::test_oled_output::fake_oled_output(),
        seesaw_tx,
        oled_handoff: None,
        hdmi: crate::render::hdmi::HdmiFramebuffer::new(),
    });
    let mut at_power = None;
    let result = run_ordinary_power_lifecycle(
        &mut store.playback,
        &mut store.runner,
        &mut store.adapter,
        &worker,
        action,
        |submitted| {
            assert_eq!(submitted, action);
            at_power = Some(std::fs::read(&store.default_path).ok());
            Ok(())
        },
    );
    assert!(power_lifecycle_ends_run(&result), "{result:?}");
    let saved = at_power.unwrap_or_else(|| panic!("no power command: {result:?}"));
    saved.map(|bytes| serde_json::from_slice(&bytes).unwrap())
}

#[test]
fn reboot_and_shutdown_write_the_waiting_autosave_first() {
    for (key, action, toast) in [
        ("system.reboot", PowerAction::Reboot, "Rebooting"),
        ("system.shutdown", PowerAction::Shutdown, "Shutting down"),
    ] {
        let mut store = edited_store("octessera-exit-save-power");
        press_turn_press(&mut store, key, 1);
        assert_eq!(store.adapter.take_power_request(), Some(action));
        assert!(!store.default_path.exists());

        let saved = run_power(&mut store, action);

        assert_eq!(saved.as_ref(), Some(&store.edited), "{key}");
        let shown = store.runner.messages_with_snapshot().unwrap();
        assert!(format!("{shown:?}").contains(toast), "{key}");
        let _ = std::fs::remove_dir_all(store.root);
    }
}

#[test]
fn a_reboot_goes_on_when_the_autosave_cannot_be_written() {
    let mut store = edited_store("octessera-exit-save-power-failed");
    press_turn_press(&mut store, "system.reboot", 1);
    std::fs::create_dir(&store.default_path).unwrap();

    assert_eq!(run_power(&mut store, PowerAction::Reboot), None);

    assert!(store.default_path.is_dir());
    let _ = std::fs::remove_dir_all(store.root);
}

/// With nothing owed, as Restart now requires, or Auto Save off, the default patch another
/// writer left on disk stays.
#[test]
fn a_power_request_owing_no_autosave_leaves_the_default_patch_alone() {
    for (action, auto_save) in [
        (PowerAction::RestartApp, true),
        (PowerAction::Reboot, true),
        (PowerAction::Reboot, false),
    ] {
        let mut store = edited_store("octessera-exit-save-power-clean");
        if auto_save {
            crate::host_power_lifecycle::save_pending_persistence_for_exit(
                &mut store.playback,
                &mut store.runner,
                &mut store.adapter,
            );
            for message in store
                .adapter
                .drain_platform_results_for_runner(&mut store.runner, 64)
            {
                dispatch_runtime_message(
                    &mut store.playback,
                    &mut store.runner,
                    &mut store.adapter,
                    message,
                )
                .unwrap();
            }
        } else {
            press_turn_press(&mut store, "autoSaveDefault", -1);
        }
        store.adapter.core.recovery_save_status = Some(Ok(()));
        assert!(
            !store.runner.owes_default_autosave(),
            "{action:?} {auto_save}"
        );
        let newer = json!({ "written": "by another" });
        std::fs::write(&store.default_path, newer.to_string()).unwrap();

        assert_eq!(run_power(&mut store, action), Some(newer), "{action:?}");
        let _ = std::fs::remove_dir_all(store.root);
    }
}

/// Hands on power requests the way both boards do and keeps the commands it was given.
struct PowerBoard {
    submitted: Vec<PowerAction>,
}

impl BoardLoop for PowerBoard {
    fn service_audio(
        &mut self,
        _playback: &mut PlaybackRuntime,
        _runner: &mut NativeRunner,
        _adapter: &mut PiHostAdapter,
    ) -> Result<(), String> {
        Ok(())
    }

    fn handle_power_request(
        &mut self,
        playback: &mut PlaybackRuntime,
        runner: &mut NativeRunner,
        adapter: &mut PiHostAdapter,
        render_worker: &RenderWorker,
    ) -> bool {
        let Some(action) = adapter.take_power_request() else {
            return false;
        };
        power_lifecycle_ends_run(&run_ordinary_power_lifecycle(
            playback,
            runner,
            adapter,
            render_worker,
            action,
            |action| {
                self.submitted.push(action);
                Ok(())
            },
        ))
    }

    fn interrupted(&self) -> bool {
        false
    }
}

/// Presses menu row `key`, runs the loop to its end and returns the power commands sent.
fn power_commands_of_a_run(key: &str, worker: &RenderWorker) -> Vec<PowerAction> {
    let mut store = edited_store("octessera-exit-save-last-picture");
    press_turn_press(&mut store, key, 1);
    let mut state = LoopState::new(HardwareRuntimeScheduler::new(
        Instant::now(),
        store.playback.last_snapshot_revision(),
    ));
    let (_midi_tx, midi_rx) = crate::runtime_handoff::channel();
    let (_input_tx, input_rx) = crate::runtime_handoff::channel();
    let (_encoder_tx, encoder_rx) = crate::runtime_handoff::channel();
    let inputs = LoopInputs {
        midi_rx: &midi_rx,
        input_rx: &input_rx,
        encoder_rx: &encoder_rx,
    };
    let mut board = PowerBoard { submitted: vec![] };
    run_runtime_loop(
        &mut state,
        &mut store.playback,
        &mut store.runner,
        &mut store.adapter,
        worker,
        &inputs,
        &mut board,
    )
    .unwrap();
    let saved: Value =
        serde_json::from_slice(&std::fs::read(&store.default_path).unwrap()).unwrap();
    assert_eq!(saved, store.edited);
    assert_eq!(store.adapter.take_power_request(), None);
    let _ = std::fs::remove_dir_all(store.root);
    board.submitted
}

const REBOOT_AND_SHUTDOWN: [(&str, PowerAction); 2] = [
    ("system.reboot", PowerAction::Reboot),
    ("system.shutdown", PowerAction::Shutdown),
];

#[test]
fn a_stalled_last_picture_does_not_stop_reboot_or_shutdown() {
    for (key, action) in REBOOT_AND_SHUTDOWN {
        let (worker, stalled) = RenderWorker::answering_last_picture_for_test(None);
        assert_eq!(power_commands_of_a_run(key, &worker), [action]);
        stalled
            .send(())
            .expect("the picture still stalls when the power command is out");
        assert!(worker.is_terminated());
    }
}

#[test]
fn a_failed_last_picture_does_not_stop_reboot_or_shutdown() {
    for (key, action) in REBOOT_AND_SHUTDOWN {
        let (seesaw_tx, _seesaw_rx) = mpsc::channel();
        let worker = RenderWorker::spawn_for_test(HardwareRenderTargets {
            oled: crate::render::test_oled_output::fake_oled_output_failing_writes(usize::MAX),
            seesaw_tx,
            oled_handoff: None,
            hdmi: crate::render::hdmi::HdmiFramebuffer::new(),
        });
        assert_eq!(power_commands_of_a_run(key, &worker), [action]);
        assert!(worker.is_terminated());
    }
}

/// Runs menu row `key` with a take running, whose file cannot get its name when `blocked`, and returns
/// every OLED frame shown, the popup's frame drawn without the lifecycle, and the names left in
/// the recordings directory.
fn power_with_a_take(
    key: &str,
    action: PowerAction,
    blocked: bool,
) -> (Vec<Arc<[u8]>>, Vec<u8>, Vec<String>) {
    let mut store = edited_store("octessera-exit-save-recording");
    let recordings = store.root.join("recordings");
    let (audio, _, _, _) = crate::audio::test_service_with_recording_dir(recordings.clone());
    audio.start_recording(1).unwrap();
    let names = || -> Vec<String> {
        std::fs::read_dir(&recordings)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect()
    };
    if blocked {
        let taken = names()[0].replace(".partial", "");
        std::fs::create_dir(recordings.join(taken)).unwrap();
    }
    store.adapter.test_set_audio(audio.clone());
    press_turn_press(&mut store, key, 1);
    assert_eq!(store.adapter.take_power_request(), Some(action));
    assert_eq!(audio.is_recording(), Ok(true));
    let (seesaw_tx, _seesaw_rx) = mpsc::channel();
    let worker = RenderWorker::spawn_for_test(HardwareRenderTargets {
        oled: crate::render::test_oled_output::fake_oled_output(),
        seesaw_tx,
        oled_handoff: None,
        hdmi: crate::render::hdmi::HdmiFramebuffer::new(),
    });
    let popup = {
        let error = playback_runtime::oled_frame::OledRuntimeErrorMetadata {
            domain: Some(playback_runtime::RuntimeErrorDomain::Recording),
            code: Some(playback_runtime::RuntimeErrorCode::OperationFailed),
            operation: Some(playback_runtime::RuntimeOperation::Recording),
            message: Some("recording left unfinished: any reason".into()),
            preset_name: None,
        };
        let scene = store.runner.capture_display_scene().unwrap();
        playback_runtime::oled_frame::render_oled_frame(
            &scene.oled_presentation_input(Default::default(), Some(error)),
        )
    };
    worker.set_recording_audio(audio.clone());
    worker.allow_native_scenes_for_test();
    let done = std::sync::atomic::AtomicBool::new(false);
    let frames = std::thread::scope(|scope| {
        let watcher = scope.spawn(|| {
            let mut frames: Vec<Arc<[u8]>> = Vec::new();
            loop {
                let last_look = done.load(std::sync::atomic::Ordering::Acquire);
                if let Some((_, frame)) = audio.latest_physical_oled_frame() {
                    if frames.last() != Some(&frame) {
                        frames.push(frame);
                    }
                }
                if last_look {
                    return frames;
                }
                std::thread::sleep(Duration::from_millis(1));
            }
        });
        let mut submitted = Vec::new();
        let result = run_ordinary_power_lifecycle(
            &mut store.playback,
            &mut store.runner,
            &mut store.adapter,
            &worker,
            action,
            |action| {
                submitted.push((action, audio.is_recording()));
                Ok(())
            },
        );
        done.store(true, std::sync::atomic::Ordering::Release);
        assert_eq!(result, Ok(()));
        assert_eq!(submitted, [(action, Ok(false))]);
        watcher.join().unwrap()
    });
    assert!(store.default_path.exists());
    assert!(!store.playback.shows_full_screen_error());
    let left = names();
    let _ = std::fs::remove_dir_all(store.root);
    (frames, popup, left)
}

#[test]
fn a_take_that_cannot_finish_is_shown_and_the_power_command_goes_out() {
    for (key, action) in REBOOT_AND_SHUTDOWN {
        let (finished, popup, left) = power_with_a_take(key, action, false);
        assert!(!left[0].contains(".partial"), "{left:?}");
        assert!(!finished.iter().any(|frame| **frame == *popup), "{key}");

        let (unfinished, popup, left) = power_with_a_take(key, action, true);
        assert!(left.iter().any(|name| name.contains(".partial")));
        assert!(unfinished.last() == finished.last(), "{key}: last picture");
        assert!(
            unfinished.iter().any(|frame| **frame == *popup),
            "{key}: the popup was not shown"
        );
    }
}

#[test]
fn a_failed_recovery_save_keeps_the_take_running() {
    let mut store = edited_store("octessera-exit-save-recovery-failed");
    let (audio, _, _, _) =
        crate::audio::test_service_with_recording_dir(store.root.join("recordings"));
    audio.start_recording(1).unwrap();
    store.adapter.test_set_audio(audio.clone());
    store.adapter.core.recovery_save_status = Some(Err("recovery failed".into()));
    let (worker, _stalled) = RenderWorker::answering_last_picture_for_test(None);

    let result = run_ordinary_power_lifecycle(
        &mut store.playback,
        &mut store.runner,
        &mut store.adapter,
        &worker,
        PowerAction::Shutdown,
        |_| panic!("no power command"),
    );

    assert!(!power_lifecycle_ends_run(&result));
    assert_eq!(audio.is_recording(), Ok(true));
    let _ = audio.stop_recording();
    let _ = std::fs::remove_dir_all(store.root);
}
