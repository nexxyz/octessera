use super::musical_event_range::MAX_NOTE_DURATION_MS;
use super::*;
use platform_core::MusicalEvent;
use realtime_engine::synth::EngineEvent;

#[test]
fn musical_events_clamp_to_engine_ranges() {
    type Matches = fn(EngineEvent) -> bool;
    let cases: [(MusicalEvent, Matches); 7] = [
        (
            MusicalEvent::NoteOn {
                channel: 8,
                note: 128,
                velocity: 1,
                duration_ms: Some(9),
            },
            |event| {
                matches!(
                    event,
                    EngineEvent::NoteOn {
                        instrument_slot: 7,
                        note: 127,
                        velocity: 1,
                        duration_ms: MIN_NOTE_DURATION_MS,
                        ..
                    }
                )
            },
        ),
        (
            MusicalEvent::NoteOn {
                channel: u8::MAX,
                note: u8::MAX,
                velocity: u8::MAX,
                duration_ms: Some(u32::MAX),
            },
            |event| {
                matches!(
                    event,
                    EngineEvent::NoteOn {
                        instrument_slot: 7,
                        note: 127,
                        velocity: 127,
                        duration_ms: MAX_NOTE_DURATION_MS,
                        ..
                    }
                )
            },
        ),
        (
            MusicalEvent::NoteOn {
                channel: 3,
                note: 60,
                velocity: 100,
                duration_ms: None,
            },
            |event| {
                matches!(
                    event,
                    EngineEvent::NoteOn {
                        instrument_slot: 3,
                        note: 60,
                        velocity: 100,
                        duration_ms: MAX_NOTE_DURATION_MS,
                        ..
                    }
                )
            },
        ),
        (
            MusicalEvent::NoteOn {
                channel: 0,
                note: 0,
                velocity: 1,
                duration_ms: Some(10),
            },
            |event| {
                matches!(
                    event,
                    EngineEvent::NoteOn {
                        instrument_slot: 0,
                        note: 0,
                        velocity: 1,
                        duration_ms: 10,
                        ..
                    }
                )
            },
        ),
        (
            MusicalEvent::NoteOff {
                channel: 9,
                note: 200,
            },
            |event| {
                matches!(
                    event,
                    EngineEvent::NoteOff {
                        instrument_slot: 7,
                        note: 127,
                        ..
                    }
                )
            },
        ),
        (
            MusicalEvent::Cc {
                channel: 12,
                controller: 200,
                value: 255,
            },
            |event| {
                matches!(
                    event,
                    EngineEvent::Cc {
                        instrument_slot: 7,
                        controller: 200,
                        value: 127,
                        ..
                    }
                )
            },
        ),
        (
            MusicalEvent::Cc {
                channel: 2,
                controller: 74,
                value: 0,
            },
            |event| {
                matches!(
                    event,
                    EngineEvent::Cc {
                        instrument_slot: 2,
                        controller: 74,
                        value: 0,
                        ..
                    }
                )
            },
        ),
    ];
    for (input, expected) in cases {
        assert!(expected(musical_engine_event(&input, None)), "{input:?}");
    }
}
