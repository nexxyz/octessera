use super::*;
use crate::native_runner::modulation::sampler::apply_sampler_assignments_for_instruments_routed;

#[test]
pub(crate) fn synth_and_sampler_events_route_to_audio_while_midi_routes_to_midi() {
    let intent = TileTriggerIntent {
        x: 0,
        y: 0,
        degree: 0,
        kind: platform_core::TileTriggerKind::Activate,
    };

    for kind in ["synth", "sampler"] {
        let mut instrument = NativeInstrumentSlot {
            kind: InstrumentType::from_wire_name(kind).unwrap(),
            ..NativeInstrumentSlot::new(0)
        };
        if kind == "sampler" {
            instrument.sample_assignments = vec![NativeSampleAssignment {
                x: 0,
                y: 0,
                sample_slot: 0,
                level: None,
                tune_semis: 0,
                tune_cents: 0,
            }];
        }
        let instruments = vec![instrument];
        let routed = apply_sampler_assignments_for_instruments_routed(
            vec![MusicalEvent::NoteOn {
                channel: 0,
                note: 64,
                velocity: 100,
                duration_ms: Some(120),
            }],
            std::slice::from_ref(&intent),
            0,
            &instruments,
            None,
            0,
            120.0,
        )
        .sounded(&instruments);

        if kind == "sampler" {
            assert!(routed.audio.is_empty());
            assert!(matches!(
                routed.tiles.as_slice(),
                [crate::TileHit {
                    instrument_slot: 0,
                    voice: 0,
                    tile: 0,
                    velocity: 1..,
                    ..
                }]
            ));
        } else {
            assert!(matches!(
                routed.audio.as_slice(),
                [MusicalEvent::NoteOn { .. }]
            ));
        }
        assert!(routed.midi.is_empty());
    }

    let instruments = vec![NativeInstrumentSlot {
        kind: InstrumentType::Midi,
        midi_enabled: true,
        midi_channel: 2,
        ..NativeInstrumentSlot::new(0)
    }];
    let routed = apply_sampler_assignments_for_instruments_routed(
        vec![MusicalEvent::NoteOn {
            channel: 0,
            note: 64,
            velocity: 100,
            duration_ms: Some(120),
        }],
        &[intent],
        0,
        &instruments,
        None,
        0,
        120.0,
    )
    .sounded(&instruments);

    assert!(routed.audio.is_empty());
    assert!(matches!(
        routed.midi.as_slice(),
        [MusicalEvent::NoteOn {
            channel: 1,
            note: 64,
            ..
        }]
    ));
}
