use super::test_adapter;
use platform_core::MusicalEvent;
use playback_runtime::{
    NativeRunner, NativeRunnerConfig, PlaybackRuntime, RunnerMessage, RuntimeConfig,
    RuntimePlatformEffect,
};
use rodio_engine_source::EngineEvent;

/// Pins the order the adapter hands the engine, as in playback-runtime's
/// `native_runner/tests/silence_fence.rs`, whose scenario this repeats: each silence after the
/// events before it. The drop itself is pinned by rodio-engine-source's queue test.
#[test]
fn a_silence_and_a_panic_leave_the_engine_only_the_events_after_them() {
    let (mut adapter, mut rx) = test_adapter();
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
