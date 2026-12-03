use super::*;

#[test]
pub(crate) fn link_event_timing_payload_round_trips_and_rejects_out_of_range() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    let mapping = |activate_delay: &str, activate_retrigger: u8| {
        json!({ "runtimeConfig": { "layers": [{ "link": { "mapping": {
            "activate": { "slot": 0, "action": "note_on", "delay": activate_delay, "retriggerCount": activate_retrigger },
            "stable": { "slot": 0, "action": "note_on", "delay": "1/3", "retriggerCount": 3 },
            "deactivate": { "slot": 0, "action": "note_off", "delay": "1/8", "retriggerCount": 5 }
        } } }] } })
    };
    runner
        .apply_config_payload(config_with(&runner, mapping("7/8", 8)))
        .unwrap();

    let layer = &runner.layers[0].link;
    assert_eq!(layer.activate_timing.delay, link_delay("7/8"));
    assert_eq!(layer.activate_timing.retrigger_count, 8);
    assert_eq!(layer.stable_timing.delay, link_delay("1/3"));
    assert_eq!(layer.deactivate_timing.retrigger_count, 5);
    let payload = runner.config_payload();
    assert_eq!(
        payload["runtimeConfig"]["layers"][0]["link"]["mapping"]["activate"]["delay"],
        "7/8"
    );
    assert_eq!(
        payload["runtimeConfig"]["layers"][0]["link"]["mapping"]["stable"]["retriggerCount"],
        3
    );
    for (delay, retrigger) in [("1", 8), ("1/16", 8), ("7/8", 9)] {
        let payload = config_with(&runner, mapping(delay, retrigger));
        assert_rejected_without_byte_changes(&mut runner, payload);
    }
}

#[test]
pub(crate) fn link_event_zero_delay_preserves_immediate_original_with_retrigger() {
    let mut runner = NativeRunner::new(NativeRunnerConfig {
        behavior_id: "keys".into(),
        ..NativeRunnerConfig::default()
    })
    .unwrap();
    runner.transport.transport = RuntimeTransportState::Playing;
    runner.layers[0].link.activate_timing.retrigger_count = 1;

    let press = device_input(&mut runner, json!({ "type": "grid_press", "x": 2, "y": 3 }));
    assert_eq!(musical_note_ons(&press).len(), 1);

    let pulses = runner.layer_step_rate_pulses(runner.active_layer_index);
    let retrigger = internal_pulses(&mut runner, pulses);
    assert_eq!(musical_note_ons(&retrigger).len(), 1);
}

/// A live press skips the On Delay and plays the On Retrig while its key is down.
#[test]
pub(crate) fn a_live_press_skips_the_on_delay_and_retriggers_while_held() {
    let mut runner = NativeRunner::new(NativeRunnerConfig {
        behavior_id: "keys".into(),
        ..NativeRunnerConfig::default()
    })
    .unwrap();
    runner.transport.transport = RuntimeTransportState::Playing;
    runner.layers[0].link.activate_timing.delay = link_delay("1/2");
    runner.layers[0].link.activate_timing.retrigger_count = 1;

    let press = device_input(&mut runner, json!({ "type": "grid_press", "x": 2, "y": 3 }));
    assert_eq!(musical_note_ons(&press).len(), 1);

    let pulses = runner.layer_step_rate_pulses(runner.active_layer_index);
    let retrigger = internal_pulses(&mut runner, pulses);
    assert_eq!(musical_note_ons(&retrigger).len(), 1);

    let pulses = runner.layer_step_rate_pulses(runner.active_layer_index);
    assert!(musical_note_ons(&internal_pulses(&mut runner, pulses)).is_empty());
}

/// A live key-up skips the Off Delay: the key goes up with the finger.
#[test]
pub(crate) fn a_live_key_up_skips_the_off_delay() {
    let mut runner = NativeRunner::new(NativeRunnerConfig {
        behavior_id: "keys".into(),
        ..NativeRunnerConfig::default()
    })
    .unwrap();
    runner.transport.transport = RuntimeTransportState::Playing;
    runner.instruments[0].note_behavior = NoteBehavior::Hold;
    runner.layers[0].link.deactivate_timing.delay = link_delay("1/2");
    let press = device_input(&mut runner, json!({ "type": "grid_press", "x": 2, "y": 3 }));
    assert_eq!(musical_note_ons(&press).len(), 1);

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

#[test]
pub(crate) fn mixed_note_off_and_note_on_use_their_own_link_timing() {
    let mut runner = NativeRunner::new(NativeRunnerConfig {
        behavior_id: "keys".into(),
        ..NativeRunnerConfig::default()
    })
    .unwrap();
    runner.transport.transport = RuntimeTransportState::Playing;
    runner.layers[0].link.deactivate_timing.delay = link_delay("0");
    runner.layers[0].link.activate_timing.delay = link_delay("1/2");
    let deactivate = platform_core::TileTriggerIntent {
        x: 2,
        y: 3,
        degree: 0,
        kind: platform_core::TileTriggerKind::Deactivate,
    };
    let activate = platform_core::TileTriggerIntent {
        x: 3,
        y: 3,
        degree: 1,
        kind: platform_core::TileTriggerKind::Activate,
    };
    let model = runner.active_engine().model().unwrap();
    hold_key(&mut runner, 0, 60);

    let immediate = runner
        .messages_with_input_result(platform_core::NativeInputResult {
            events: vec![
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
            emitted_events: vec![],
            mapped_intents: vec![activate.clone()],
            event_intents: vec![Some(deactivate), Some(activate)],
            live_tiles: Vec::new(),
            waiting_offs: Vec::new(),
            model,
        })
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
    runner.layers[0].link.activate_timing.delay = link_delay("1/2");
    let model = runner.active_engine().model().unwrap();

    let immediate = runner
        .messages_with_input_result(platform_core::NativeInputResult {
            events: vec![platform_core::MusicalEvent::NoteOn {
                channel: 0,
                note: 60,
                velocity: 96,
                duration_ms: Some(150),
            }],
            emitted_events: vec![],
            mapped_intents: vec![],
            event_intents: vec![None],
            live_tiles: Vec::new(),
            waiting_offs: Vec::new(),
            model,
        })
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
    let model = runner.active_engine().model().unwrap();

    let result = runner.messages_with_input_result(platform_core::NativeInputResult {
        events: vec![platform_core::MusicalEvent::NoteOn {
            channel: 0,
            note: 60,
            velocity: 96,
            duration_ms: Some(150),
        }],
        emitted_events: vec![],
        mapped_intents: vec![],
        event_intents: vec![],
        live_tiles: Vec::new(),
        waiting_offs: Vec::new(),
        model,
    });

    assert!(result
        .unwrap_err()
        .contains("event intent metadata length mismatch"));
}

#[test]
pub(crate) fn same_note_events_with_distinct_link_timing_are_split_before_dedupe() {
    let mut runner = NativeRunner::new(NativeRunnerConfig {
        behavior_id: "keys".into(),
        ..NativeRunnerConfig::default()
    })
    .unwrap();
    runner.transport.transport = RuntimeTransportState::Playing;
    runner.layers[0].link.activate_timing.delay = link_delay("0");
    runner.layers[0].link.stable_timing.delay = link_delay("1/2");
    let activate = platform_core::TileTriggerIntent {
        x: 2,
        y: 3,
        degree: 0,
        kind: platform_core::TileTriggerKind::Activate,
    };
    let stable = platform_core::TileTriggerIntent {
        x: 2,
        y: 3,
        degree: 0,
        kind: platform_core::TileTriggerKind::Stable,
    };
    let model = runner.active_engine().model().unwrap();

    let immediate = runner
        .messages_with_input_result(platform_core::NativeInputResult {
            events: vec![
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
            emitted_events: vec![],
            mapped_intents: vec![activate.clone(), stable.clone()],
            event_intents: vec![Some(activate), Some(stable)],
            live_tiles: Vec::new(),
            waiting_offs: Vec::new(),
            model,
        })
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
    runner.layers[0].link.activate_timing.delay = link_delay("1/2");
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
    runner.layers[0].link.stable_timing.retrigger_count = 2;
    let intent = |kind| platform_core::TileTriggerIntent {
        x: 2,
        y: 3,
        degree: 0,
        kind,
    };
    let (activate, stable) = (
        intent(platform_core::TileTriggerKind::Activate),
        intent(platform_core::TileTriggerKind::Stable),
    );
    let hit = |velocity| platform_core::MusicalEvent::NoteOn {
        channel: 0,
        note: 66,
        velocity,
        duration_ms: Some(150),
    };
    let model = runner.active_engine().model().unwrap();

    let now = runner
        .messages_with_input_result(platform_core::NativeInputResult {
            events: vec![hit(96), hit(88)],
            emitted_events: vec![],
            mapped_intents: vec![activate.clone(), stable.clone()],
            event_intents: vec![Some(activate), Some(stable)],
            live_tiles: Vec::new(),
            waiting_offs: Vec::new(),
            model,
        })
        .unwrap();
    assert_eq!(musical_note_ons(&now), vec![(0, 66)]);

    let pulses = runner.layer_step_rate_pulses(runner.active_layer_index);
    let repeats = pulse_by_pulse(&mut runner, pulses);
    assert_eq!(musical_note_ons(&repeats), vec![(0, 66), (0, 66)]);
    let after = pulse_by_pulse(&mut runner, pulses);
    assert!(musical_note_ons(&after).is_empty());
}
