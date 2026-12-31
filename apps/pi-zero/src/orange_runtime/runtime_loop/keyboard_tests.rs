use crate::host_adapter::PiHostAdapter;
use crate::runtime_output::observe_snapshot_messages;
use playback_runtime::RunnerMessage;
use serde_json::json;

#[test]
fn accepted_snapshot_ingestion_updates_orange_keyboard_gate() {
    let root = crate::test_temp_dir::unique_temp_path("octessera-orange-keyboard-snapshot");
    let (audio, _, _, _) = crate::audio::test_service_with_prep_sender();
    let mut host = PiHostAdapter::with_directories(
        audio,
        root.join("store"),
        root.join("samples"),
        std::sync::Arc::new(|_| {}),
        false,
    )
    .unwrap();
    let control = crate::keyboard_capture::KeyboardCaptureControl::new(true);
    host.core.set_keyboard_capture_control(control.clone());
    observe_snapshot_messages(
        &host,
        &[RunnerMessage::Snapshot {
            snapshot: json!({"hdmi":{"mode":"live-grid"}}),
            oled: None,
        }],
    );
    assert!(control.is_enabled());
    observe_snapshot_messages(
        &host,
        &[RunnerMessage::Snapshot {
            snapshot: json!({"hdmi":{"mode":"terminal"}}),
            oled: None,
        }],
    );
    assert!(!control.is_enabled());
    let _ = std::fs::remove_dir_all(root);
}
