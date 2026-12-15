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
    assert!(rig.adapter.transport_stop_requested().is_some());

    press(&mut rig, json!({"type":"button_shift","pressed":false}));

    assert!(!crate::hardware_runtime_scheduler::is_playing(
        &rig.playback
    ));
    assert!(rig.adapter.transport_stop_requested().is_none());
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

fn transport(rig: &super::stale_autosave_tests::Rig) -> playback_runtime::RuntimeTransportState {
    rig.playback.last_status().unwrap().transport.clone()
}

fn deferred_work(rig: &mut super::stale_autosave_tests::Rig) {
    crate::runtime_dispatch::handle_deferred_host_work(
        &mut rig.playback,
        &mut rig.runner,
        &mut rig.adapter,
    )
    .unwrap();
}

#[test]
fn an_export_stop_leaves_a_stopped_or_paused_transport_as_it_is() {
    for pause in [false, true] {
        let mut rig = rig(false, false);
        if pause {
            press(&mut rig, json!({"type":"button_s","pressed":true}));
            press(&mut rig, json!({"type":"button_s","pressed":true}));
        }
        let before = transport(&rig);
        assert_ne!(before, playback_runtime::RuntimeTransportState::Playing);
        rig.adapter
            .core
            .platform_service
            .test_request_transport_stop();

        deferred_work(&mut rig);

        assert!(rig.adapter.transport_stop_requested().is_none());
        assert_eq!(transport(&rig), before);
        let _ = std::fs::remove_dir_all(&rig.root);
    }
}

#[test]
fn an_export_stop_stops_a_playing_transport_and_is_acknowledged_by_the_tick() {
    let mut rig = rig(false, false);
    press(&mut rig, json!({"type":"button_s","pressed":true}));
    assert!(crate::hardware_runtime_scheduler::is_playing(&rig.playback));
    rig.adapter
        .core
        .platform_service
        .test_request_transport_stop();

    deferred_work(&mut rig);

    assert_eq!(
        transport(&rig),
        playback_runtime::RuntimeTransportState::Stopped
    );
    assert!(rig.adapter.transport_stop_requested().is_none());
    let _ = std::fs::remove_dir_all(&rig.root);
}
