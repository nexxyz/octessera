use super::*;

#[test]
pub(crate) fn delay_stamps_payload_round_trips_and_rejects_out_of_range() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    let mut tiles = vec![0; GRID_WIDTH * GRID_HEIGHT];
    tiles[3 * GRID_WIDTH + 2] = 4;
    tiles[5] = 1;
    let link = |first: Value, tiles: &[u64]| {
        json!({ "runtimeConfig": { "layers": [{ "link": {
            "delayStamps": [
                first,
                { "delay": "1/3", "retriggerCount": 3 },
                { "delay": "0", "retriggerCount": 0 },
                { "delay": "1/8", "retriggerCount": 5 }
            ],
            "delayStampTiles": tiles
        } }] } })
    };
    let full = json!({ "delay": "7/8", "retriggerCount": 8 });
    runner
        .apply_config_payload(config_with(&runner, link(full.clone(), &tiles)))
        .unwrap();

    let layer = &runner.layers[0].link;
    assert_eq!(layer.stamp_timing(1).delay, link_delay("7/8"));
    assert_eq!(layer.stamp_timing(1).retrigger_count, 8);
    assert_eq!(layer.stamp_timing(2).delay, link_delay("1/3"));
    assert_eq!(layer.stamp_timing(4).retrigger_count, 5);
    assert_eq!(
        (layer.tile_delay_stamp(2, 3), layer.tile_delay_stamp(5, 0)),
        (4, 1)
    );
    let payload = runner.config_payload();
    let saved = &payload["runtimeConfig"]["layers"][0]["link"];
    assert_eq!(saved["delayStamps"][0], full);
    assert_eq!(saved["delayStamps"][1]["retriggerCount"], 3);
    assert_eq!(saved["delayStampTiles"], json!(tiles));
    for stamp in [
        json!({ "delay": "1", "retriggerCount": 8 }),
        json!({ "delay": "1/16", "retriggerCount": 8 }),
        json!({ "delay": "7/8", "retriggerCount": 9 }),
    ] {
        let payload = config_with(&runner, link(stamp, &tiles));
        assert_rejected_without_byte_changes(&mut runner, payload);
    }
    let mut beyond = tiles.clone();
    beyond[0] = 5;
    let payload = config_with(&runner, link(full, &beyond));
    assert_rejected_without_byte_changes(&mut runner, payload);
}

#[test]
pub(crate) fn link_event_zero_delay_preserves_immediate_original_with_retrigger() {
    let mut runner = NativeRunner::new(NativeRunnerConfig {
        behavior_id: "keys".into(),
        ..NativeRunnerConfig::default()
    })
    .unwrap();
    runner.transport.transport = RuntimeTransportState::Playing;
    runner.wait_a_step_before_the_first();
    runner.layers[0].link.stamp_every_tile("0", 1);

    let on = layer_event(
        &mut runner,
        0,
        (2, 3),
        platform_core::TileTriggerKind::Activate,
    );
    assert_eq!(musical_note_ons(&on).len(), 1);

    let pulses = runner.layer_step_rate_pulses(runner.active_layer_index);
    let retrigger = internal_pulses(&mut runner, pulses);
    assert_eq!(musical_note_ons(&retrigger).len(), 1);
}

/// A live press on a stamped tile plays at once, never waiting for the stamp's Delay, and its
/// Retrig splits the rest of the step while the key is down; nothing repeats in the steps after.
#[test]
pub(crate) fn a_live_press_on_a_stamped_tile_plays_at_once_and_retriggers_its_step() {
    let mut runner = NativeRunner::new(NativeRunnerConfig {
        behavior_id: "keys".into(),
        ..NativeRunnerConfig::default()
    })
    .unwrap();
    runner.transport.transport = RuntimeTransportState::Playing;
    runner.wait_a_step_before_the_first();
    runner.layers[0].link.stamp_every_tile("1/2", 1);

    let press = device_input(&mut runner, json!({ "type": "grid_press", "x": 2, "y": 3 }));
    assert_eq!(musical_note_ons(&press).len(), 1);

    let pulses = runner.layer_step_rate_pulses(runner.active_layer_index);
    let retrigger = internal_pulses(&mut runner, pulses);
    assert_eq!(musical_note_ons(&retrigger).len(), 1);

    let pulses = runner.layer_step_rate_pulses(runner.active_layer_index);
    assert!(musical_note_ons(&internal_pulses(&mut runner, pulses)).is_empty());
}

/// A Note Preview press on a generative world and a Looper press play live on Live Inst (I2 here,
/// so the layer's own events stay apart) and ratchet by their tile's stamp Retrig through the rest
/// of the step; a press on an unpainted tile plays no copies.
#[test]
pub(crate) fn note_preview_and_looper_presses_ratchet_by_their_tiles_stamp() {
    for behavior in ["life", "looper"] {
        for (x, copies) in [(2, 2), (5, 0)] {
            let mut runner = NativeRunner::new(NativeRunnerConfig {
                behavior_id: behavior.into(),
                ..NativeRunnerConfig::default()
            })
            .unwrap();
            runner.transport.transport = RuntimeTransportState::Playing;
            runner.wait_a_step_before_the_first();
            let link = &mut runner.layers[0].link;
            link.note_preview = true;
            link.live_slot = 1;
            link.set_stamp(1, "1/2", 2);
            link.paint_tile(2, 3, 1);
            runner.refresh_all_layer_links();
            let live = |messages: &[RunnerMessage]| {
                musical_note_ons(messages)
                    .into_iter()
                    .filter(|(channel, _)| *channel == 1)
                    .count()
            };
            let pulses = runner.layer_step_rate_pulses(0);
            internal_pulses(&mut runner, pulses);
            let press = device_input(&mut runner, json!({ "type": "grid_press", "x": x, "y": 3 }));
            let step = (1..pulses)
                .map(|_| live(&internal_pulses(&mut runner, 1)))
                .sum::<usize>();
            assert_eq!(
                (live(&press), step),
                (1, copies),
                "{behavior} tile ({x}, 3)"
            );
        }
    }
}

/// A live key-up skips its tile's Delay Stamp: the key goes up with the finger.
#[test]
pub(crate) fn a_live_key_up_skips_its_tiles_delay_stamp() {
    let mut runner = NativeRunner::new(NativeRunnerConfig {
        behavior_id: "keys".into(),
        ..NativeRunnerConfig::default()
    })
    .unwrap();
    runner.transport.transport = RuntimeTransportState::Playing;
    runner.wait_a_step_before_the_first();
    runner.instruments[0].note_behavior = NoteBehavior::Hold;
    let press = device_input(&mut runner, json!({ "type": "grid_press", "x": 2, "y": 3 }));
    assert_eq!(musical_note_ons(&press).len(), 1);
    runner.layers[0].link.stamp_every_tile("1/2", 0);

    let release = device_input(
        &mut runner,
        json!({ "type": "grid_release", "x": 2, "y": 3 }),
    );
    let note_off = |messages: &[RunnerMessage]| {
        messages.iter().any(|message| matches!(
            message,
            RunnerMessage::MusicalEvents { events }
                if events.iter().any(|event| matches!(event, platform_core::MusicalEvent::NoteOff { .. }))
        ))
    };
    assert!(note_off(&release));

    let pulses = runner.layer_step_rate_pulses(runner.active_layer_index);
    assert!(!note_off(&internal_pulses(&mut runner, pulses)));
}

/// An Off from an unstamped tile plays at once while an On from a stamped tile waits.
#[test]
pub(crate) fn note_off_and_note_on_use_the_stamps_of_their_own_tiles() {
    let mut runner = NativeRunner::new(NativeRunnerConfig {
        behavior_id: "keys".into(),
        ..NativeRunnerConfig::default()
    })
    .unwrap();
    runner.transport.transport = RuntimeTransportState::Playing;
    runner.wait_a_step_before_the_first();
    runner.layers[0].link.set_stamp(1, "1/2", 0);
    runner.layers[0].link.paint_tile(3, 3, 1);
    let deactivate = platform_core::TileTriggerIntent {
        x: 2,
        y: 3,
        degree: 0,
        kind: platform_core::TileTriggerKind::Deactivate,
        intensity: platform_core::DEFAULT_TILE_INTENSITY,
    };
    let activate = platform_core::TileTriggerIntent {
        x: 3,
        y: 3,
        degree: 1,
        kind: platform_core::TileTriggerKind::Activate,
        intensity: platform_core::DEFAULT_TILE_INTENSITY,
    };
    hold_key(&mut runner, 0, 60);

    let immediate = runner
        .routed_outside_step_messages(
            0,
            vec![
                platform_core::MusicalEvent::NoteOff {
                    channel: 0,
                    note: 60,
                },
                platform_core::MusicalEvent::NoteOn {
                    channel: 0,
                    note: 62,
                    velocity: 96,
                    duration_ms: Some(150),
                },
            ],
            &[Some(deactivate), Some(activate)],
        )
        .unwrap();

    assert!(immediate.iter().any(|message| matches!(
        message,
        RunnerMessage::MusicalEvents { events }
            if events.iter().any(|event| matches!(event, platform_core::MusicalEvent::NoteOff { .. }))
    )));
    assert!(musical_note_ons(&immediate).is_empty());

    let pulses = runner.layer_step_rate_pulses(runner.active_layer_index);
    let delayed = internal_pulses(&mut runner, pulses);

    assert_eq!(musical_note_ons(&delayed), vec![(0, 62)]);
}

#[test]
pub(crate) fn events_without_mapped_intents_bypass_link_timing() {
    let mut runner = NativeRunner::new(NativeRunnerConfig {
        behavior_id: "keys".into(),
        ..NativeRunnerConfig::default()
    })
    .unwrap();
    runner.transport.transport = RuntimeTransportState::Playing;
    runner.wait_a_step_before_the_first();
    runner.layers[0].link.stamp_every_tile("1/2", 0);

    let immediate = runner
        .routed_outside_step_messages(
            0,
            vec![platform_core::MusicalEvent::NoteOn {
                channel: 0,
                note: 60,
                velocity: 96,
                duration_ms: Some(150),
            }],
            &[None],
        )
        .unwrap();

    assert_eq!(musical_note_ons(&immediate), vec![(0, 60)]);

    let pulses = runner.layer_step_rate_pulses(runner.active_layer_index);
    let delayed = internal_pulses(&mut runner, pulses);

    assert!(musical_note_ons(&delayed).is_empty());
}

#[test]
pub(crate) fn link_routing_rejects_event_intent_length_mismatch() {
    let mut runner = NativeRunner::new(NativeRunnerConfig {
        behavior_id: "keys".into(),
        ..NativeRunnerConfig::default()
    })
    .unwrap();

    let result = runner.routed_outside_step_messages(
        0,
        vec![platform_core::MusicalEvent::NoteOn {
            channel: 0,
            note: 60,
            velocity: 96,
            duration_ms: Some(150),
        }],
        &[],
    );

    assert!(result
        .unwrap_err()
        .contains("event intent metadata length mismatch"));
}

/// Two Ons of one note from tiles with different stamps route apart, so dedupe never merges the
/// waiting one into the one that plays now.
#[test]
pub(crate) fn same_note_events_from_tiles_of_different_stamps_are_split_before_dedupe() {
    let mut runner = NativeRunner::new(NativeRunnerConfig {
        behavior_id: "keys".into(),
        ..NativeRunnerConfig::default()
    })
    .unwrap();
    runner.transport.transport = RuntimeTransportState::Playing;
    runner.wait_a_step_before_the_first();
    runner.layers[0].link.set_stamp(1, "1/2", 0);
    runner.layers[0].link.paint_tile(3, 3, 1);
    let activate = platform_core::TileTriggerIntent {
        x: 2,
        y: 3,
        degree: 0,
        kind: platform_core::TileTriggerKind::Activate,
        intensity: platform_core::DEFAULT_TILE_INTENSITY,
    };
    let stable = platform_core::TileTriggerIntent {
        x: 3,
        y: 3,
        degree: 0,
        kind: platform_core::TileTriggerKind::Activate,
        intensity: platform_core::DEFAULT_TILE_INTENSITY,
    };

    let immediate = runner
        .routed_outside_step_messages(
            0,
            vec![
                platform_core::MusicalEvent::NoteOn {
                    channel: 0,
                    note: 60,
                    velocity: 80,
                    duration_ms: Some(150),
                },
                platform_core::MusicalEvent::NoteOn {
                    channel: 0,
                    note: 60,
                    velocity: 96,
                    duration_ms: Some(150),
                },
            ],
            &[Some(activate), Some(stable)],
        )
        .unwrap();

    assert_eq!(musical_note_ons(&immediate), vec![(0, 60)]);

    let pulses = runner.layer_step_rate_pulses(runner.active_layer_index);
    let delayed = internal_pulses(&mut runner, pulses);

    assert_eq!(musical_note_ons(&delayed), vec![(0, 60)]);
}

#[test]
pub(crate) fn delayed_link_queue_clears_on_transport_reset() {
    let mut runner = NativeRunner::new(NativeRunnerConfig {
        behavior_id: "keys".into(),
        ..NativeRunnerConfig::default()
    })
    .unwrap();
    runner.transport.transport = RuntimeTransportState::Playing;
    runner.wait_a_step_before_the_first();
    runner.layers[0].link.stamp_every_tile("1/2", 0);
    device_input(&mut runner, json!({ "type": "grid_press", "x": 2, "y": 3 }));
    runner.reset_transport_position();

    let pulses = runner.layer_step_rate_pulses(runner.active_layer_index);
    let tick = internal_pulses(&mut runner, pulses);

    assert!(musical_note_ons(&tick).is_empty());
}

/// One hit of a pitch per tick: a Retrig chain whose first hit lands on a tick that already
/// plays the pitch merges into it, and its repeats later in the step still sound.
#[test]
pub(crate) fn a_retrig_chain_merges_its_first_hit_and_keeps_its_repeats() {
    let mut runner = NativeRunner::new(NativeRunnerConfig {
        behavior_id: "keys".into(),
        ..NativeRunnerConfig::default()
    })
    .unwrap();
    runner.transport.transport = RuntimeTransportState::Playing;
    runner.wait_a_step_before_the_first();
    runner.layers[0].link.set_stamp(1, "0", 2);
    runner.layers[0].link.paint_tile(3, 3, 1);
    let intent = |x, kind| platform_core::TileTriggerIntent {
        x,
        y: 3,
        degree: 0,
        kind,
        intensity: platform_core::DEFAULT_TILE_INTENSITY,
    };
    let (activate, stable) = (
        intent(2, platform_core::TileTriggerKind::Activate),
        intent(3, platform_core::TileTriggerKind::Stable),
    );
    let hit = |velocity| platform_core::MusicalEvent::NoteOn {
        channel: 0,
        note: 66,
        velocity,
        duration_ms: Some(150),
    };

    let now = runner
        .routed_outside_step_messages(0, vec![hit(96), hit(88)], &[Some(activate), Some(stable)])
        .unwrap();
    assert_eq!(musical_note_ons(&now), vec![(0, 66)]);

    let pulses = runner.layer_step_rate_pulses(runner.active_layer_index);
    let repeats = pulse_by_pulse(&mut runner, pulses);
    assert_eq!(musical_note_ons(&repeats), vec![(0, 66), (0, 66)]);
    let after = pulse_by_pulse(&mut runner, pulses);
    assert!(musical_note_ons(&after).is_empty());
}
