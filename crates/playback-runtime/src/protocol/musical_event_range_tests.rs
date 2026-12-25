use super::musical_event_range::MAX_NOTE_DURATION_MS;
use super::*;
use platform_core::MusicalEvent;

#[test]
fn musical_events_clamp_to_engine_ranges() {
    let cases = [
        (
            MusicalEvent::NoteOn {
                channel: 8,
                note: 128,
                velocity: 1,
                duration_ms: Some(9),
            },
            ClampedMusicalEvent::NoteOn {
                channel: 7,
                note: 127,
                velocity: 1,
                duration_ms: MIN_NOTE_DURATION_MS,
            },
        ),
        (
            MusicalEvent::NoteOn {
                channel: 8,
                note: 128,
                velocity: 0,
                duration_ms: Some(9),
            },
            ClampedMusicalEvent::NoteOff {
                channel: 7,
                note: 127,
            },
        ),
        (
            MusicalEvent::NoteOn {
                channel: u8::MAX,
                note: u8::MAX,
                velocity: u8::MAX,
                duration_ms: Some(u32::MAX),
            },
            ClampedMusicalEvent::NoteOn {
                channel: 7,
                note: 127,
                velocity: 127,
                duration_ms: MAX_NOTE_DURATION_MS,
            },
        ),
        (
            MusicalEvent::NoteOn {
                channel: 3,
                note: 60,
                velocity: 100,
                duration_ms: None,
            },
            ClampedMusicalEvent::NoteOn {
                channel: 3,
                note: 60,
                velocity: 100,
                duration_ms: MAX_NOTE_DURATION_MS,
            },
        ),
        (
            MusicalEvent::NoteOn {
                channel: 0,
                note: 0,
                velocity: 1,
                duration_ms: Some(10),
            },
            ClampedMusicalEvent::NoteOn {
                channel: 0,
                note: 0,
                velocity: 1,
                duration_ms: 10,
            },
        ),
        (
            MusicalEvent::NoteOff {
                channel: 9,
                note: 200,
            },
            ClampedMusicalEvent::NoteOff {
                channel: 7,
                note: 127,
            },
        ),
        (
            MusicalEvent::Cc {
                channel: 12,
                controller: 200,
                value: 255,
            },
            ClampedMusicalEvent::Cc {
                channel: 7,
                controller: 200,
                value: 127,
            },
        ),
        (
            MusicalEvent::Cc {
                channel: 2,
                controller: 74,
                value: 0,
            },
            ClampedMusicalEvent::Cc {
                channel: 2,
                controller: 74,
                value: 0,
            },
        ),
    ];
    for (input, expected) in cases {
        assert_eq!(clamp_musical_event(&input), expected, "{input:?}");
    }
}
