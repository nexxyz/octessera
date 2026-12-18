//! The host's silence fence, as the tests hear it: a silence, Stop's or a Panic's, drops the
//! engine events queued before it in the same call, as the host's musical queue does
//! (rodio-engine-source's `only_musical_events_sent_after_the_last_all_notes_off_are_played`
//! pins that rule on the real queue).

use super::*;

/// What the engine still plays of `messages`: the engine messages after the last silence.
pub(super) fn engine_messages_after_silences(messages: &[RunnerMessage]) -> Vec<RunnerMessage> {
    let mut kept = Vec::new();
    for message in messages {
        match message {
            RunnerMessage::SilenceInternalAudio => kept.clear(),
            RunnerMessage::PlatformEffects { effects }
                if effects.contains(&RuntimePlatformEffect::MidiPanic) =>
            {
                kept.clear()
            }
            RunnerMessage::MusicalEvents { .. } => kept.push(message.clone()),
            _ => {}
        }
    }
    kept
}

/// The fence scenario the desktop and Pi host adapters replay (copied there) against their real queues
/// (`host_adapter_tests/silence_fence.rs`, `host_adapter/silence_fence_tests.rs`): notes A and B
/// sit before a silence and a Panic, note C and a Cc after them.
pub(crate) fn fence_scenario() -> Vec<RunnerMessage> {
    let note = |note| RunnerMessage::MusicalEvents {
        events: vec![MusicalEvent::NoteOn {
            channel: 0,
            note,
            velocity: 90,
            duration_ms: None,
        }],
    };
    vec![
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
    ]
}

/// Pins the model above on the shared scenario; the host adapters' tests pin the real queues to it.
#[test]
fn a_silence_and_a_panic_drop_only_the_events_before_them() {
    let kept = engine_messages_after_silences(&fence_scenario());

    assert_eq!(kept, fence_scenario()[4..].to_vec());
}
