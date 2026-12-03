use super::RaspberryBoardLoop;
use crate::audio::AudioManager;
use crate::audio_stream_health::AudioStreamHealth;
use crate::host_adapter::PiHostAdapter;
use crate::runtime_loop::BoardLoop;
use playback_runtime::{AudioOptimization, AudioOutputSet};
use std::sync::Arc;

#[test]
fn a_lost_jack_stream_ends_the_raspberry_loop_with_the_jack_fault() {
    let health = AudioStreamHealth::new("Jack".into());
    let manager = AudioManager::with_test_jack(health.clone());
    let root = crate::test_temp_dir::unique_temp_path("octessera-raspberry-board-loop");
    let mut adapter = PiHostAdapter::new(
        Some(manager.service()),
        root.join("store"),
        root.join("samples"),
        Arc::new(|_| {}),
        false,
        AudioOutputSet::jack(),
    );
    let (mut playback, mut runner) =
        crate::runtime_init::new_runtime(AudioOptimization::Latency, true).unwrap();
    let mut board = RaspberryBoardLoop {
        audio_manager: Some(manager),
    };
    assert!(board
        .service_audio(&mut playback, &mut runner, &mut adapter)
        .is_ok());

    health.log(cpal::StreamError::DeviceNotAvailable);

    assert_eq!(
        board
            .service_audio(&mut playback, &mut runner, &mut adapter)
            .unwrap_err(),
        "required Jack audio stream faulted"
    );
    let _ = std::fs::remove_dir_all(root);
}
