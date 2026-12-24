//! Driving a layer's Arp by routing events straight into its Link, as a step routes them.

use super::*;

/// A Keys layer with an Arp in `mode` and `octaves` Octaves.
pub(super) fn arp_runner(mode: ArpMode, octaves: u8) -> NativeRunner {
    let mut runner = NativeRunner::new(NativeRunnerConfig {
        behavior_id: "keys".into(),
        ..NativeRunnerConfig::default()
    })
    .unwrap();
    runner.layers[0].link.arp.mode = mode;
    runner.layers[0].link.arp.octave_spread = octaves;
    runner
}

pub(super) fn bind(runner: &mut NativeRunner, key: &str, value: Value) {
    assert!(
        runner.apply_param_binding_value(key, value, &mut Default::default()),
        "{key}"
    );
}

/// What layer 0 plays at once of `events` from tile 0, 0, routed outside a step.
pub(super) fn route(
    runner: &mut NativeRunner,
    events: Vec<platform_core::MusicalEvent>,
) -> RoutedMusicalEvents {
    let intents = events
        .iter()
        .map(|event| {
            Some(platform_core::TileTriggerIntent {
                x: 0,
                y: 0,
                degree: 0,
                intensity: platform_core::DEFAULT_TILE_INTENSITY,
                kind: if matches!(event, platform_core::MusicalEvent::NoteOff { .. }) {
                    platform_core::TileTriggerKind::Deactivate
                } else {
                    platform_core::TileTriggerKind::Activate
                },
            })
        })
        .collect::<Vec<_>>();
    let routed = runner
        .route_outside_step(
            0,
            super::super::super::algorithm::LinkRoutingInput {
                events,
                event_intents: &intents,
                transpose_offset: 0,
            },
        )
        .unwrap();
    routed.sounded(&runner.instruments)
}

pub(super) fn note_on(note: u8) -> platform_core::MusicalEvent {
    platform_core::MusicalEvent::NoteOn {
        channel: 0,
        note,
        velocity: 96,
        duration_ms: None,
    }
}

pub(super) fn note_off(note: u8) -> platform_core::MusicalEvent {
    platform_core::MusicalEvent::NoteOff { channel: 0, note }
}
