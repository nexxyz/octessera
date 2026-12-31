use super::OrangeBoardLoop;
use crate::audio::AudioManager;
use crate::audio_stream_health::AudioStreamHealth;
use crate::candidate_readiness::CandidateReadiness;
use crate::host_adapter::PiHostAdapter;
use crate::orange_runtime::OrangeStartupReadinessGate;
use crate::power_lifecycle::{PowerAction, PowerLifecyclePhase};
use crate::render_loop::RenderWorker;
use crate::runtime_loop::BoardLoop;
use playback_runtime::AudioOptimization;
use std::sync::Arc;

#[test]
fn a_lost_jack_stream_ends_the_orange_loop_with_the_jack_fault() {
    let health = AudioStreamHealth::new("Jack".into());
    let mut manager = AudioManager::with_test_jack(health.clone());
    let root = crate::test_temp_dir::unique_temp_path("octessera-orange-board-loop");
    let mut adapter = PiHostAdapter::with_directories(
        manager.service(),
        root.join("store"),
        root.join("samples"),
        Arc::new(|_| {}),
        false,
    )
    .unwrap();
    let (mut playback, mut runner) =
        crate::runtime_init::new_runtime(AudioOptimization::Latency, false).unwrap();
    let mut readiness_gate = OrangeStartupReadinessGate::default();
    let mut candidate_readiness = CandidateReadiness::new(None, "orange-board-loop".into());
    let mut board = OrangeBoardLoop {
        audio_manager: &mut manager,
        readiness_gate: &mut readiness_gate,
        candidate_readiness: &mut candidate_readiness,
        power_result: None,
    };
    assert!(board
        .service_audio(&mut playback, &mut runner, &mut adapter)
        .is_ok());

    health.log(cpal::StreamError::DeviceNotAvailable);

    assert_eq!(
        board
            .service_audio(&mut playback, &mut runner, &mut adapter)
            .unwrap_err(),
        "Orange Jack audio stream faulted"
    );
    let _ = std::fs::remove_dir_all(root);
}

/// No root helper answers here, so a power command that went out comes back as not submitted.
#[test]
fn a_stalled_or_failed_last_picture_still_sends_the_orange_power_command() {
    for (action, answer) in [PowerAction::Reboot, PowerAction::Shutdown]
        .into_iter()
        .flat_map(|action| {
            [None, Some(Err("test OLED write rejected".into()))].map(|answer| (action, answer))
        })
    {
        let mut manager = AudioManager::with_test_jack(AudioStreamHealth::new("Jack".into()));
        let root = crate::test_temp_dir::unique_temp_path("octessera-orange-last-picture");
        let mut adapter = PiHostAdapter::with_directories(
            manager.service(),
            root.join("store"),
            root.join("samples"),
            Arc::new(|_| {}),
            false,
        )
        .unwrap();
        adapter.core.recovery_save_status = Some(Ok(()));
        adapter.test_set_power_request(action);
        let (mut playback, mut runner) =
            crate::runtime_init::new_runtime(AudioOptimization::Latency, false).unwrap();
        let mut readiness_gate = OrangeStartupReadinessGate::default();
        let mut candidate_readiness = CandidateReadiness::new(None, "orange-last-picture".into());
        let mut board = OrangeBoardLoop {
            audio_manager: &mut manager,
            readiness_gate: &mut readiness_gate,
            candidate_readiness: &mut candidate_readiness,
            power_result: None,
        };
        let stalls = answer.is_none();
        let (render, stalled) = RenderWorker::answering_last_picture_for_test(answer);

        assert!(board.handle_power_request(&mut playback, &mut runner, &mut adapter, &render));

        assert_eq!(stalled.send(()).is_ok(), stalls);
        let failure = board.power_result.unwrap().unwrap_err();
        assert_eq!(failure.action, action);
        assert_eq!(failure.phase, PowerLifecyclePhase::PowerSubmit);
        assert_eq!(adapter.take_power_request(), None);
        assert!(render.is_terminated());
        let _ = std::fs::remove_dir_all(root);
    }
}
