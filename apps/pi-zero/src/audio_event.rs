use playback_runtime::{clamp_musical_event, ClampedMusicalEvent, MusicalEvent, TempoAnchor};
use rodio_engine_source::EngineEvent;
use std::time::Instant;

pub(crate) fn musical_event_to_engine_event(
    event: &MusicalEvent,
    at: Option<Instant>,
) -> EngineEvent {
    match clamp_musical_event(event) {
        ClampedMusicalEvent::NoteOn {
            channel,
            note,
            velocity,
            duration_ms,
        } => EngineEvent::NoteOn {
            instrument_slot: channel,
            note,
            velocity,
            duration_ms,
            at,
        },
        ClampedMusicalEvent::NoteOff { channel, note } => EngineEvent::NoteOff {
            instrument_slot: channel,
            note,
            at,
        },
        ClampedMusicalEvent::Cc {
            channel,
            controller,
            value,
        } => EngineEvent::Cc {
            instrument_slot: channel,
            controller,
            value,
            at,
        },
    }
}

pub(crate) fn tempo_anchor_to_engine_event(
    anchor: &TempoAnchor,
    at: Option<Instant>,
) -> EngineEvent {
    EngineEvent::TempoAnchor {
        anchor: anchor.engine_anchor(),
        at,
    }
}

#[cfg(test)]
mod tests {
    use super::musical_event_to_engine_event;
    use playback_runtime::MusicalEvent;
    use rodio_engine_source::EngineEvent;

    #[test]
    fn shared_musical_event_mapping_clamps_engine_values() {
        let note_on = |velocity| {
            let event = MusicalEvent::NoteOn {
                channel: u8::MAX,
                note: u8::MAX,
                velocity,
                duration_ms: None,
            };
            musical_event_to_engine_event(&event, None)
        };
        assert!(matches!(note_on(0), EngineEvent::NoteOff { note: 127, .. }));
        assert!(matches!(
            note_on(255),
            EngineEvent::NoteOn {
                note: 127,
                velocity: 127,
                duration_ms: 86_400_000,
                ..
            }
        ));
    }
}
