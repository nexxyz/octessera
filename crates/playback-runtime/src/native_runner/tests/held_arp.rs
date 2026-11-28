use super::*;

#[test]
pub(crate) fn a_new_held_arp_batch_drops_the_last_runs_pending_notes() {
    let mut runner = NativeRunner::new(NativeRunnerConfig {
        behavior_id: "keys".into(),
        ..NativeRunnerConfig::default()
    })
    .unwrap();
    runner.transport.transport = RuntimeTransportState::Playing;
    runner.layers[0].link.arp.mode = ArpMode::Up;
    runner.layers[0].link.arp.source = ArpSource::Held;
    for y in [1, 3] {
        device_input(&mut runner, json!({ "type": "grid_press", "x": 0, "y": y }));
    }
    assert_eq!(runner.delayed_link_events[0].len(), 1, "two lit: one waits");

    device_input(&mut runner, json!({ "type": "grid_press", "x": 0, "y": 5 }));

    assert_eq!(
        runner.delayed_link_events[0].len(),
        2,
        "three lit: two wait, none left from the run before"
    );
}

/// Hands `events` from tiles `x` of row 0 to the layer's routing, as a step does, and returns the
/// internal note-ons that sound at once.
fn play_link_events(runner: &mut NativeRunner, notes: &[(usize, u8)]) -> Vec<u8> {
    let events = notes
        .iter()
        .map(|(_, note)| MusicalEvent::NoteOn {
            channel: 0,
            note: *note,
            velocity: 100,
            duration_ms: Some(150),
        })
        .collect::<Vec<_>>();
    let intents = notes
        .iter()
        .map(|(x, _)| {
            Some(platform_core::TileTriggerIntent {
                x: *x,
                y: 0,
                degree: 0,
                kind: platform_core::TileTriggerKind::Activate,
            })
        })
        .collect::<Vec<_>>();
    let transpose_offset = runner.play_transpose_offset_for_layer(0);
    let routed = runner
        .route_events_with_link_timing(
            0,
            super::super::algorithm::LinkRoutingInput {
                events,
                event_intents: &intents,
                transpose_offset,
            },
        )
        .unwrap()
        .sounded(&runner.instruments);
    routed
        .audio
        .iter()
        .filter_map(|event| match event {
            MusicalEvent::NoteOn { note, .. } => Some(*note),
            _ => None,
        })
        .collect()
}

#[test]
pub(crate) fn a_held_arp_replays_its_held_notes_through_the_current_transpose() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.instruments[0].note_behavior = NoteBehavior::Hold;
    runner.sync_engine_runtime_config();
    runner.layers[0].link.arp.mode = ArpMode::ChordStrike;
    runner.layers[0].link.arp.source = ArpSource::Held;
    runner.transport.transport = RuntimeTransportState::Playing;

    let chord = play_link_events(&mut runner, &[(0, 60), (1, 64), (2, 67)]);
    assert_eq!(chord, vec![60, 64, 67]);

    runner.handle_play_transpose_grid_press(2, 3);
    assert_eq!(runner.play_transpose_offset_for_layer(0), 2);

    let with_a = play_link_events(&mut runner, &[(3, 69)]);
    assert_eq!(with_a, vec![62, 66, 69, 71]);
}

/// A stepped Arp on a Hold instrument plays each note of its run for the Arp's own Length: a tile
/// letting go before its note comes leaves the queued note in the run.
#[test]
pub(crate) fn a_queued_arp_note_on_a_hold_instrument_outlives_its_tiles_release() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.instruments[0].note_behavior = NoteBehavior::Hold;
    runner.sync_engine_runtime_config();
    runner.layers[0].link.arp.mode = ArpMode::Up;
    runner.transport.transport = RuntimeTransportState::Playing;
    let queued = |runner: &NativeRunner| {
        runner.delayed_link_events[0]
            .iter()
            .flat_map(|entry| &entry.events.keys)
            .filter(|event| {
                matches!(event, crate::native_runner::held_keys::KeyEvent::Press(press) if press.pitch == 64)
            })
            .count()
    };

    assert_eq!(play_link_events(&mut runner, &[(0, 60), (1, 64)]), vec![60]);
    assert_eq!(queued(&runner), 1);
    runner
        .route_events_with_link_timing(
            0,
            super::super::algorithm::LinkRoutingInput {
                events: vec![MusicalEvent::NoteOff {
                    channel: 0,
                    note: 64,
                }],
                event_intents: &[Some(platform_core::TileTriggerIntent {
                    x: 1,
                    y: 0,
                    degree: 0,
                    kind: platform_core::TileTriggerKind::Deactivate,
                })],
                transpose_offset: 0,
            },
        )
        .unwrap();
    assert_eq!(queued(&runner), 1, "the queued Arp note stays");
}

/// A held Arp on a Drum keeps two tiles of one note on different pads apart: both stay down, and
/// letting one go leaves the other.
#[test]
pub(crate) fn a_held_arp_keeps_one_note_on_two_drum_pads_apart() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.instruments[0].kind = InstrumentType::Drum;
    runner.instruments[0].drum_config["assignments"] = json!([
        { "x": 0, "y": 0, "voice": 0 },
        { "x": 1, "y": 0, "voice": 1 },
    ]);
    runner.layers[0].link.arp.mode = ArpMode::Up;
    runner.layers[0].link.arp.source = ArpSource::Held;
    runner.transport.transport = RuntimeTransportState::Playing;
    let pads = |runner: &NativeRunner| {
        runner.link_arp.keys[0]
            .iter()
            .map(|key| key.sound.pad())
            .collect::<Vec<_>>()
    };
    play_link_events(&mut runner, &[(0, 60)]);
    play_link_events(&mut runner, &[(1, 60)]);
    assert_eq!(pads(&runner), [Some(0), Some(1)]);
    runner
        .route_events_with_link_timing(
            0,
            super::super::algorithm::LinkRoutingInput {
                events: vec![MusicalEvent::NoteOff {
                    channel: 0,
                    note: 60,
                }],
                event_intents: &[Some(platform_core::TileTriggerIntent {
                    x: 0,
                    y: 0,
                    degree: 0,
                    kind: platform_core::TileTriggerKind::Deactivate,
                })],
                transpose_offset: 0,
            },
        )
        .unwrap();
    assert_eq!(pads(&runner), [Some(1)]);
}
