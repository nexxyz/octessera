use super::stale_autosave_tests::rig;
use super::*;
use serde_json::json;

fn press(rig: &mut super::stale_autosave_tests::Rig, input: serde_json::Value) {
    crate::runtime_dispatch::dispatch(
        &mut rig.playback,
        &mut rig.runner,
        &mut rig.adapter,
        HostMessage::DeviceInput {
            input,
            request_snapshot: None,
        },
    )
    .unwrap();
}

#[test]
fn an_approval_that_asked_for_a_stop_stops_the_transport_and_is_acknowledged() {
    let mut rig = rig(false, false);
    press(&mut rig, json!({"type":"button_s","pressed":true}));
    assert!(crate::hardware_runtime_scheduler::is_playing(&rig.playback));
    rig.adapter
        .core
        .platform_service
        .test_request_transport_stop();
    assert!(rig.adapter.transport_stop_requested());

    press(&mut rig, json!({"type":"button_shift","pressed":false}));

    assert!(!crate::hardware_runtime_scheduler::is_playing(
        &rig.playback
    ));
    assert!(!rig.adapter.transport_stop_requested());
    let _ = std::fs::remove_dir_all(&rig.root);
}

#[test]
fn the_runner_refuses_play_while_the_transfer_holds_playback() {
    let mut rig = rig(false, false);
    let hold = rig.adapter.core.platform_service.playback_hold_flag();
    hold.store(true, std::sync::atomic::Ordering::Release);

    press(&mut rig, json!({"type":"button_s","pressed":true}));
    assert!(!crate::hardware_runtime_scheduler::is_playing(
        &rig.playback
    ));

    hold.store(false, std::sync::atomic::Ordering::Release);
    press(&mut rig, json!({"type":"button_s","pressed":true}));
    assert!(crate::hardware_runtime_scheduler::is_playing(&rig.playback));
    let _ = std::fs::remove_dir_all(&rig.root);
}
