//! Main on the board's `Restore backup?` card, through the loop's input dispatch and a scene
//! drawn by the render worker: a press answers only once the OLED drew the question, and not
//! while a full-screen runtime error covers it.

use super::*;
use crate::hardware_runtime_scheduler::SNAPSHOT_TICK;
use crate::render::HardwareRenderTargets;
use crate::setup_portal::SetupPortalEnvironment;
use crate::setup_portal_files::SetupPortalPaths;
use crate::usb_config::UsbAudioOut;
use playback_runtime::{
    HostMessage, NativeRunnerConfig, RuntimeConfig, RuntimeUserDataTransferPhase,
};
use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::Path;
use std::sync::{mpsc, Arc};

const MAIN_PRESS: &str = r#"{"type":"encoder_press","id":"main"}"#;

fn write_store(root: &Path) {
    let store = root.join("store");
    for dir in ["store", "samples", "recordings", "screen-recordings"] {
        std::fs::create_dir_all(root.join(dir)).unwrap();
    }
    let documents = playback_runtime::split_system_patch_documents(
        &crate::user_data_archive::canonical_defaults(),
    )
    .unwrap();
    let patch = serde_json::to_vec(&documents.patch).unwrap();
    std::fs::write(
        store.join("system.json"),
        serde_json::to_vec(&documents.system).unwrap(),
    )
    .unwrap();
    std::fs::write(crate::platform_service::default_patch_path(&store), &patch).unwrap();
    std::fs::write(crate::platform_service::current_patch_path(&store), &patch).unwrap();
}

fn press(
    playback: &mut PlaybackRuntime,
    runner: &mut NativeRunner,
    adapter: &mut PiHostAdapter,
    input: &str,
) {
    crate::runtime_dispatch::dispatch(
        playback,
        runner,
        adapter,
        HostMessage::DeviceInput {
            input: serde_json::from_str(input).unwrap(),
            request_snapshot: None,
        },
    )
    .unwrap();
}

fn card_line(runner: &NativeRunner, prefix: &str) -> String {
    runner
        .test_display_lines()
        .into_iter()
        .find_map(|line| line.strip_prefix(prefix).map(str::to_owned))
        .unwrap_or_else(|| panic!("no {prefix:?} on {:?}", runner.test_display_lines()))
}

fn asks_restore(runner: &NativeRunner) -> bool {
    runner.test_display_title() == "Restore backup?"
}

fn upload_backup(root: &Path, port: &str, code: &str) {
    let plan = crate::user_data_archive::build_export_plan(
        crate::user_data_archive::UserDataDirs {
            store: &root.join("store"),
            samples: &root.join("samples"),
            recordings: &root.join("recordings"),
            screen_recordings: &root.join("screen-recordings"),
        },
        false,
    )
    .unwrap();
    let mut archive = Vec::new();
    crate::user_data_archive::write_archive(&plan, &mut archive).unwrap();
    let mut stream = TcpStream::connect(format!("127.0.0.1:{port}")).unwrap();
    write!(
        stream,
        "POST /restore HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nX-Octessera-Transfer-Code: {code}\r\nContent-Length: {}\r\n\r\n",
        archive.len()
    )
    .unwrap();
    stream.write_all(&archive).unwrap();
    stream.shutdown(std::net::Shutdown::Write).unwrap();
    let mut response = String::new();
    stream.read_to_string(&mut response).unwrap();
    assert!(response.starts_with("HTTP/1.1 202"), "{response}");
}

/// Captures the runner's current scene and hands it to the render worker, as the loop does.
fn submit_scene(
    pump: &mut NativeScenePump,
    playback: &PlaybackRuntime,
    runner: &mut NativeRunner,
    adapter: &mut PiHostAdapter,
    worker: &RenderWorker,
) {
    let due = DisplaySnapshotDue {
        one_shot: true,
        continuous: false,
    };
    pump.submit(
        Instant::now() + SNAPSHOT_TICK,
        due,
        playback,
        runner,
        adapter,
        worker,
    )
    .expect("scene submitted");
}

fn wait_until_drawn(pump: &mut NativeScenePump, runner: &mut NativeRunner) {
    let deadline = Instant::now() + crate::test_hang_guard::TEST_HANG_GUARD;
    while !pump.pending.is_empty() {
        assert!(Instant::now() < deadline, "the render worker drew nothing");
        std::thread::sleep(std::time::Duration::from_millis(1));
        pump.poll(runner);
    }
}

struct BackupCard {
    playback: PlaybackRuntime,
    runner: NativeRunner,
    adapter: PiHostAdapter,
    port: String,
    code: String,
}

/// A board showing the Backup/Restore card, its startup errors dismissed, its transport playing
/// when `playing`.
fn backup_card(root: &Path, playing: bool) -> BackupCard {
    write_store(root);
    let public = root.join("setup-public");
    let mut adapter = PiHostAdapter::new_with_setup_environment(
        None,
        root.join("store"),
        root.join("samples"),
        Arc::new(|_| {}),
        false,
        UsbAudioOut::Jack,
        SetupPortalEnvironment::test(
            SetupPortalPaths {
                request: root.join("setup-request").join("start"),
                current: public.join("current.json"),
                public,
            },
            0,
        ),
    );
    let mut playback = PlaybackRuntime::new(RuntimeConfig::default());
    let mut runner = NativeRunner::new(NativeRunnerConfig {
        jack_audio_required: true,
        ..NativeRunnerConfig::default()
    })
    .unwrap();
    runner.skip_startup_splash();
    crate::runtime_output::initialize_host_state(&mut playback, &mut runner, &mut adapter).unwrap();
    for _ in 0..10 {
        if playback.latched_errors().is_empty() {
            break;
        }
        for pressed in [true, false] {
            let back = crate::input::neokey_message(0, pressed).unwrap();
            crate::runtime_dispatch::dispatch(&mut playback, &mut runner, &mut adapter, back)
                .unwrap();
        }
    }
    assert!(playback.latched_errors().is_empty());
    if playing {
        for pressed in [true, false] {
            let play = HostMessage::DeviceInput {
                input: serde_json::json!({"type":"button_s","pressed":pressed}),
                request_snapshot: None,
            };
            crate::runtime_dispatch::dispatch(&mut playback, &mut runner, &mut adapter, play)
                .unwrap();
        }
        assert!(crate::hardware_runtime_scheduler::is_playing(&playback));
    }

    runner.test_focus_menu_item("system.backupRestore").unwrap();
    press(&mut playback, &mut runner, &mut adapter, MAIN_PRESS);
    let port = card_line(&runner, "PORT ");
    let code = card_line(&runner, "CODE ");
    BackupCard {
        playback,
        runner,
        adapter,
        port,
        code,
    }
}

/// A render worker past its first OLED write.
fn started_worker() -> RenderWorker {
    let (seesaw_tx, _seesaw_rx) = mpsc::channel();
    let worker = RenderWorker::spawn_for_test(HardwareRenderTargets {
        oled: crate::render::test_oled_output::fake_oled_output(),
        seesaw_tx,
        oled_handoff: None,
        hdmi: crate::render::hdmi::HdmiFramebuffer::new(),
    });
    worker
        .publish_initial_native_scene(
            crate::render_loop::test_scenes::test_scene(),
            Default::default(),
            None,
        )
        .unwrap();
    worker
}

/// Uploads a backup and hands the transfer's status to the runtime, which then asks to restore it.
fn ask_restore(
    playback: &mut PlaybackRuntime,
    runner: &mut NativeRunner,
    adapter: &mut PiHostAdapter,
    root: &Path,
    (port, code): (&str, &str),
) {
    upload_backup(root, port, code);
    while let Some(status) = adapter.take_transfer_status() {
        crate::runtime_dispatch::dispatch_runtime_message(playback, runner, adapter, status)
            .unwrap();
    }
    assert!(asks_restore(runner));
}

fn latch_storage_error(
    playback: &mut PlaybackRuntime,
    runner: &mut NativeRunner,
    adapter: &mut PiHostAdapter,
) {
    let failure = HostMessage::RuntimeResult {
        result: playback_runtime::RuntimeStoreResult::RuntimeFailure {
            error: playback_runtime::RuntimeErrorFacts::new(
                playback_runtime::RuntimeErrorDomain::Storage,
                playback_runtime::RuntimeErrorCode::OperationFailed,
                playback_runtime::RuntimeOperation::StoreSaveDefault,
                Some("save failed".into()),
            ),
        },
    };
    crate::runtime_dispatch::dispatch_runtime_message(playback, runner, adapter, failure).unwrap();
    assert!(playback.shows_full_screen_error());
}

#[test]
fn main_answers_restore_backup_only_once_the_board_drew_it() {
    let root = crate::test_temp_dir::unique_temp_path("octessera-pi-drawn-restore-question");
    let BackupCard {
        mut playback,
        mut runner,
        mut adapter,
        port,
        code,
    } = backup_card(&root, false);
    let worker = started_worker();
    let mut pump = NativeScenePump::new(Instant::now());
    submit_scene(&mut pump, &playback, &mut runner, &mut adapter, &worker);
    wait_until_drawn(&mut pump, &mut runner);
    assert_eq!(
        runner.drawn_transfer_question(),
        None,
        "the ready card asks nothing"
    );

    ask_restore(
        &mut playback,
        &mut runner,
        &mut adapter,
        &root,
        (&port, &code),
    );
    submit_scene(&mut pump, &playback, &mut runner, &mut adapter, &worker);

    press(&mut playback, &mut runner, &mut adapter, MAIN_PRESS);
    assert!(
        asks_restore(&runner),
        "a press before the question was drawn is used up"
    );

    wait_until_drawn(&mut pump, &mut runner);
    assert_eq!(
        runner.drawn_transfer_question(),
        Some(RuntimeUserDataTransferPhase::ConfirmRestore)
    );

    latch_storage_error(&mut playback, &mut runner, &mut adapter);
    submit_scene(&mut pump, &playback, &mut runner, &mut adapter, &worker);
    wait_until_drawn(&mut pump, &mut runner);
    assert_eq!(
        runner.drawn_transfer_question(),
        None,
        "a full-screen runtime error covers the question"
    );
    for pressed in [true, false] {
        let back = crate::input::neokey_message(0, pressed).unwrap();
        crate::runtime_dispatch::dispatch(&mut playback, &mut runner, &mut adapter, back).unwrap();
    }
    assert!(
        !playback.shows_full_screen_error(),
        "Back dismissed the error"
    );
    assert!(asks_restore(&runner));
    submit_scene(&mut pump, &playback, &mut runner, &mut adapter, &worker);
    wait_until_drawn(&mut pump, &mut runner);
    assert_eq!(
        runner.drawn_transfer_question(),
        Some(RuntimeUserDataTransferPhase::ConfirmRestore)
    );
    press(&mut playback, &mut runner, &mut adapter, MAIN_PRESS);
    assert!(!asks_restore(&runner), "Main confirmed the restore");

    let _ = worker.publish_shutdown();
    drop(adapter);
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn a_superseded_scene_never_counts_its_question_as_drawn() {
    let root = crate::test_temp_dir::unique_temp_path("octessera-pi-superseded-restore-question");
    let BackupCard {
        mut playback,
        mut runner,
        mut adapter,
        port,
        code,
    } = backup_card(&root, true);
    let worker = started_worker();
    let (entered, release) = worker.block_next_native_scene_for_test();
    let mut pump = NativeScenePump::new(Instant::now());
    submit_scene(&mut pump, &playback, &mut runner, &mut adapter, &worker);
    entered
        .recv_timeout(crate::test_hang_guard::TEST_HANG_GUARD)
        .expect("the worker holds the ready card");

    ask_restore(
        &mut playback,
        &mut runner,
        &mut adapter,
        &root,
        (&port, &code),
    );
    for _ in 0..2 {
        let turn = HostMessage::DeviceInput {
            input: serde_json::json!({"type":"encoder_turn","id":"main","delta":1}),
            request_snapshot: Some(false),
        };
        crate::runtime_dispatch::dispatch_runtime_message(
            &mut playback,
            &mut runner,
            &mut adapter,
            turn,
        )
        .unwrap();
        submit_scene(&mut pump, &playback, &mut runner, &mut adapter, &worker);
    }
    pump.poll(&mut runner);
    assert_eq!(
        pump.pending.len(),
        2,
        "the newer question scene superseded the queued one"
    );
    assert_eq!(
        runner.drawn_transfer_question(),
        None,
        "the superseded question was never drawn"
    );

    release.send(()).unwrap();
    wait_until_drawn(&mut pump, &mut runner);
    assert_eq!(
        runner.drawn_transfer_question(),
        Some(RuntimeUserDataTransferPhase::ConfirmRestore)
    );

    let _ = worker.publish_shutdown();
    drop(adapter);
    let _ = std::fs::remove_dir_all(root);
}
