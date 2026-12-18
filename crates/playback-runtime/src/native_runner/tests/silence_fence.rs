//! The host's silence fence, as the tests hear it: a silence, Stop's or a Panic's, drops the
//! engine events queued before it in the same call, as the host's musical queue does.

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
