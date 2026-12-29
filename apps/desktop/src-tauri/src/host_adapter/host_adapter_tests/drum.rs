use super::{next_event, test_adapter};
use playback_runtime::{PadEvent, PadHit, RuntimeErrorCode};
use rodio_engine_source::EngineEvent;

#[test]
fn desktop_pad_hit_is_typed_musical_audio_not_midi_and_rejects_invalid_fields() {
    let (mut adapter, mut rx) = test_adapter();
    let hit = PadHit {
        instrument_slot: 1,
        voice: 7,
        pad: 9,
        pitch_cents: -2450,
        velocity: 100,
        length_ms: None,
        midi_note: 36,
    };
    adapter
        .handle_runtime_pad_event(&PadEvent::Hit(hit.clone()), None)
        .unwrap();
    assert!(matches!(
        next_event(&mut rx),
        EngineEvent::PadHit {
            instrument_slot: 1,
            voice: 7,
            pad: 9,
            pitch_cents: -2450,
            velocity: 100,
            ..
        }
    ));
    adapter
        .handle_runtime_pad_event(
            &PadEvent::Release {
                instrument_slot: 1,
                voice: 7,
                pad: 9,
            },
            None,
        )
        .unwrap();
    assert!(matches!(
        next_event(&mut rx),
        EngineEvent::PadRelease {
            instrument_slot: 1,
            voice: 7,
            pad: 9,
            ..
        }
    ));
    for invalid in [
        PadHit {
            instrument_slot: 8,
            ..hit.clone()
        },
        PadHit {
            voice: 8,
            ..hit.clone()
        },
        PadHit {
            pitch_cents: 4801,
            ..hit.clone()
        },
        PadHit {
            velocity: 0,
            ..hit.clone()
        },
        PadHit {
            velocity: 128,
            ..hit
        },
    ] {
        assert_eq!(
            adapter
                .handle_runtime_pad_event(&PadEvent::Hit(invalid), None)
                .unwrap_err()
                .facts
                .code,
            RuntimeErrorCode::InvalidPayload
        );
    }
    assert!(rx.try_recv().is_err());
}
