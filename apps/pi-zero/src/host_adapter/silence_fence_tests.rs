use super::*;
use crate::usb_config::UsbAudioOut;
use platform_core::MusicalEvent;
use playback_runtime::{
    NativeRunner, NativeRunnerConfig, PlaybackRuntime, RunnerMessage, RuntimeConfig,
};

/// Pins the order the adapter hands the engine, as in playback-runtime's
/// `native_runner/tests/silence_fence.rs`, whose scenario this repeats: each silence after the
/// events before it. The drop itself is pinned by rodio-engine-source's queue test.
#[test]
fn raspberry_silence_and_panic_leave_the_engine_only_the_events_after_them() {
    struct RemovedAtEnd(std::path::PathBuf);
    impl Drop for RemovedAtEnd {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
    let temp = RemovedAtEnd(crate::test_temp_dir::unique_temp_path("octessera-pi-fence"));
    let root = &temp.0;
    let (audio, _, mut rx, _) =
        crate::audio::test_service_with_recording_dir(root.join("recordings"));
    let mut adapter = PiHostAdapter::new(
        Some(audio),
        root.join("store"),
        root.join("samples"),
        Arc::new(|_| {}),
        false,
        UsbAudioOut::Jack,
    );
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    let mut playback = PlaybackRuntime::new(RuntimeConfig::default());
    let note = |note| RunnerMessage::MusicalEvents {
        events: vec![MusicalEvent::NoteOn {
            channel: 0,
            note,
            velocity: 90,
            duration_ms: None,
        }],
    };
    let messages = vec![
        note(60),
        RunnerMessage::SilenceInternalAudio,
        note(62),
        RunnerMessage::PlatformEffects {
            effects: vec![RuntimePlatformEffect::MidiPanic],
        },
        note(64),
        RunnerMessage::MusicalEvents {
            events: vec![MusicalEvent::Cc {
                channel: 0,
                controller: 20,
                value: 99,
            }],
        },
    ];

    playback
        .dispatch_runner_messages(messages, &mut runner, &mut adapter)
        .unwrap();

    let mut played = Vec::new();
    while let Ok(event) = rx.try_recv() {
        match event {
            EngineEvent::AllNotesOff => played.clear(),
            EngineEvent::NoteOn { note, .. } => played.push(format!("note {note}")),
            EngineEvent::NoteOff { note, .. } => played.push(format!("off {note}")),
            EngineEvent::Cc {
                controller, value, ..
            } => played.push(format!("cc {controller} {value}")),
            _ => {}
        }
    }
    assert_eq!(played, ["note 64", "cc 20 99"]);
}
