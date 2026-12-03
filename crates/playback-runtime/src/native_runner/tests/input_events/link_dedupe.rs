use super::*;

fn audio_events(messages: &[RunnerMessage]) -> Vec<platform_core::MusicalEvent> {
    messages
        .iter()
        .filter_map(|message| match message {
            RunnerMessage::MusicalEvents { events } => Some(events.as_slice()),
            _ => None,
        })
        .flatten()
        .cloned()
        .collect()
}

/// What the first step of 1/8 plays, its twelve pulses one at a time.
fn advance_twelve_pulses(runner: &mut NativeRunner) -> RoutedMusicalEvents {
    let mut events = RoutedMusicalEvents::default();
    for _ in 0..12 {
        runner.transport.current_ppqn_pulse += 1;
        events.extend(runner.advance_algorithm().unwrap());
    }
    events
}

fn intent(kind: platform_core::TileTriggerKind) -> platform_core::TileTriggerIntent {
    platform_core::TileTriggerIntent {
        x: 2,
        y: 3,
        degree: 0,
        kind,
    }
}

fn note_ons(events: &[platform_core::MusicalEvent]) -> Vec<(u8, u8, u8, Option<u32>)> {
    events
        .iter()
        .filter_map(|event| match event {
            platform_core::MusicalEvent::NoteOn {
                channel,
                note,
                velocity,
                duration_ms,
            } => Some((*channel, *note, *velocity, *duration_ms)),
            _ => None,
        })
        .collect()
}

#[test]
pub(crate) fn canonical_default_life_first_tick_keeps_expected_note_ons() {
    let payload: Value =
        serde_json::from_str(include_str!("../../../../../../config/default.json")).unwrap();
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.apply_config_payload(payload).unwrap();
    runner.test_set_midi_enabled(true);
    runner.send(HostMessage::MidiRealtimeStart).unwrap();

    let step_pulses = runner.layer_step_rate_pulses(runner.active_layer_index);
    let first = internal_pulses(&mut runner, step_pulses);

    assert_eq!(
        musical_note_ons(&first)
            .into_iter()
            .filter(|(channel, _)| *channel == 0)
            .collect::<Vec<_>>(),
        vec![(0, 62), (0, 66), (0, 69), (0, 74)]
    );
}

#[test]
pub(crate) fn coalesced_24_pulses_preserve_cross_tick_retriggers() {
    let payload: Value =
        serde_json::from_str(include_str!("../../../../../../config/default.json")).unwrap();
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.apply_config_payload(payload).unwrap();
    runner.test_set_midi_enabled(true);
    runner.send(HostMessage::MidiRealtimeStart).unwrap();

    let messages = internal_pulses(&mut runner, 24);
    let notes = musical_note_ons(&messages)
        .into_iter()
        .filter(|(channel, _)| *channel == 0)
        .collect::<Vec<_>>();

    assert_eq!(
        notes,
        vec![
            (0, 62),
            (0, 66),
            (0, 69),
            (0, 74),
            (0, 59),
            (0, 64),
            (0, 66),
            (0, 69),
            (0, 71),
            (0, 74),
            (0, 62),
            (0, 66),
            (0, 69),
            (0, 74),
        ]
    );
}

#[test]
pub(crate) fn a_release_between_presses_of_one_key_on_one_tick_plays_before_them() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    let activate = intent(platform_core::TileTriggerKind::Activate);
    let deactivate = intent(platform_core::TileTriggerKind::Deactivate);
    let model = runner.active_engine().model().unwrap();
    let messages = runner
        .messages_with_input_result(platform_core::NativeInputResult {
            events: vec![
                platform_core::MusicalEvent::NoteOn {
                    channel: 0,
                    note: 60,
                    velocity: 70,
                    duration_ms: Some(150),
                },
                platform_core::MusicalEvent::NoteOn {
                    channel: 0,
                    note: 60,
                    velocity: 110,
                    duration_ms: Some(150),
                },
                platform_core::MusicalEvent::NoteOff {
                    channel: 0,
                    note: 60,
                },
                platform_core::MusicalEvent::NoteOn {
                    channel: 0,
                    note: 60,
                    velocity: 80,
                    duration_ms: Some(150),
                },
            ],
            emitted_events: vec![],
            mapped_intents: vec![activate.clone(), deactivate.clone(), activate.clone()],
            event_intents: vec![
                Some(activate.clone()),
                Some(activate),
                Some(deactivate),
                Some(intent(platform_core::TileTriggerKind::Activate)),
            ],
            live_tiles: Vec::new(),
            waiting_offs: Vec::new(),
            model,
        })
        .unwrap();

    assert_eq!(
        audio_events(&messages),
        vec![platform_core::MusicalEvent::NoteOn {
            channel: 0,
            note: 60,
            velocity: 110,
            duration_ms: Some(150),
        }]
    );
}

#[test]
pub(crate) fn same_note_from_two_layers_on_one_tick_is_one_hit() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.transport.transport = RuntimeTransportState::Playing;
    runner.layers[1].link.activate_slot = 0;
    runner.layers[1].link.deactivate_slot = 0;
    runner.transport.layer_algorithm_step_pulses[0] = 12;
    runner.transport.layer_algorithm_step_pulses[1] = 12;
    runner.layers[1].link.note_preview = true;

    let messages = internal_pulses(&mut runner, 12);
    let notes = musical_note_ons(&messages);

    assert!(!notes.is_empty());
    assert!(notes
        .iter()
        .all(|candidate| { notes.iter().filter(|other| *other == candidate).count() == 1 }));
}

#[test]
pub(crate) fn two_instruments_on_one_midi_channel_send_the_louder_hit_once() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    for instrument in runner.instruments.iter_mut().take(2) {
        instrument.kind = InstrumentType::Midi;
        instrument.midi_enabled = true;
        instrument.midi_channel = 4;
    }
    let activate = intent(platform_core::TileTriggerKind::Activate);
    let model = runner.active_engine().model().unwrap();
    let messages = runner
        .messages_with_input_result(platform_core::NativeInputResult {
            events: vec![
                platform_core::MusicalEvent::NoteOn {
                    channel: 0,
                    note: 60,
                    velocity: 80,
                    duration_ms: None,
                },
                platform_core::MusicalEvent::NoteOn {
                    channel: 1,
                    note: 60,
                    velocity: 100,
                    duration_ms: None,
                },
            ],
            emitted_events: vec![],
            mapped_intents: vec![activate.clone(), activate.clone()],
            event_intents: vec![Some(activate.clone()), Some(activate)],
            live_tiles: Vec::new(),
            waiting_offs: Vec::new(),
            model,
        })
        .unwrap();
    let midi = messages
        .iter()
        .find_map(|message| match message {
            RunnerMessage::MidiEvents { events } => Some(note_ons(events)),
            _ => None,
        })
        .unwrap();

    assert_eq!(midi, vec![(3, 60, 100, Some(150))]);
}

#[test]
pub(crate) fn sampler_tiles_with_the_same_sample_and_pitch_dedupe_to_one_voice() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.instruments[0].kind = InstrumentType::Sampler;
    runner.instruments[0].sample_assignments = vec![
        NativeSampleAssignment {
            x: 2,
            y: 3,
            sample_slot: 2,
            level: None,
            tune_semis: 0,
            tune_cents: 0,
        },
        NativeSampleAssignment {
            x: 4,
            y: 3,
            sample_slot: 2,
            level: None,
            tune_semis: 0,
            tune_cents: 0,
        },
    ];
    let first = intent(platform_core::TileTriggerKind::Activate);
    let second = platform_core::TileTriggerIntent {
        x: 4,
        y: 3,
        ..first.clone()
    };
    let model = runner.active_engine().model().unwrap();
    let messages = runner
        .messages_with_input_result(platform_core::NativeInputResult {
            events: vec![
                platform_core::MusicalEvent::NoteOn {
                    channel: 0,
                    note: 60,
                    velocity: 70,
                    duration_ms: Some(120),
                },
                platform_core::MusicalEvent::NoteOn {
                    channel: 0,
                    note: 64,
                    velocity: 110,
                    duration_ms: Some(120),
                },
            ],
            emitted_events: vec![],
            mapped_intents: vec![first.clone(), second.clone()],
            event_intents: vec![Some(first), Some(second)],
            live_tiles: Vec::new(),
            waiting_offs: Vec::new(),
            model,
        })
        .unwrap();

    assert!(note_ons(&audio_events(&messages)).is_empty());
    assert_eq!(tile_hit_ons(&messages), vec![(0, 2)]);
}

#[test]
pub(crate) fn due_retrigger_and_fresh_identical_note_remain_two_events() {
    let mut probe = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    probe.transport.transport = RuntimeTransportState::Playing;
    let first_tick = advance_twelve_pulses(&mut probe).pressed_sounds();
    let expected = first_tick
        .audio
        .into_iter()
        .find(|event| matches!(event, platform_core::MusicalEvent::NoteOn { .. }))
        .expect("first life tick note");

    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.transport.transport = RuntimeTransportState::Playing;
    runner.layers[0].link.activate_timing.retrigger_count = 1;
    let activate = intent(platform_core::TileTriggerKind::Activate);
    let immediate = runner
        .route_events_with_link_timing(
            0,
            super::super::super::algorithm::LinkRoutingInput {
                events: vec![expected.clone()],
                event_intents: &[Some(activate)],
                transpose_offset: 0,
            },
        )
        .unwrap()
        .pressed_sounds();
    assert_eq!(immediate.audio, vec![expected.clone()]);

    let events = advance_twelve_pulses(&mut runner).pressed_sounds();
    assert_eq!(
        events
            .audio
            .iter()
            .filter(|event| *event == &expected)
            .count(),
        2
    );
}

#[test]
pub(crate) fn probability_filtering_happens_before_local_dedupe() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    let mut payload = runner.config_payload();
    let mut cells = vec![false; 64];
    for (x, y) in [(4, 4), (4, 5), (4, 6)] {
        cells[y * 8 + x] = true;
    }
    payload["runtimeConfig"]["layers"][0]["build"]["savedState"]["cells"] = json!(cells);
    runner.apply_config_payload(payload).unwrap();
    runner.layers[0].link.trigger_probability_mode = TriggerProbabilityMode::Custom;
    runner.layers[0]
        .trigger_probability_map
        .fill(TileProbability::Full);
    runner.layers[0].trigger_probability_map[5 * 8 + 3] = TileProbability::Zero;
    runner.layers[0].link.x_velocity = NativeValueLane {
        enabled: true,
        from: 10,
        to: 110,
        grid_offset: 0,
        curve: LaneCurve::Linear,
    };
    runner.transport.transport = RuntimeTransportState::Playing;

    let step_pulses = runner.layer_step_rate_pulses(runner.active_layer_index);
    let messages = internal_pulses(&mut runner, step_pulses);

    assert_eq!(
        note_ons(&audio_events(&messages))
            .into_iter()
            .filter(|(channel, ..)| *channel == 0)
            .collect::<Vec<_>>(),
        vec![(0, 71, 81, Some(150))]
    );
}

#[test]
pub(crate) fn a_note_off_after_a_press_of_its_key_on_one_tick_plays_before_the_loudest_press() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    let activate = intent(platform_core::TileTriggerKind::Activate);
    let model = runner.active_engine().model().unwrap();
    let messages = runner
        .messages_with_input_result(platform_core::NativeInputResult {
            events: vec![
                platform_core::MusicalEvent::NoteOn {
                    channel: 0,
                    note: 60,
                    velocity: 50,
                    duration_ms: None,
                },
                platform_core::MusicalEvent::Cc {
                    channel: 0,
                    controller: 74,
                    value: 40,
                },
                platform_core::MusicalEvent::NoteOff {
                    channel: 0,
                    note: 60,
                },
                platform_core::MusicalEvent::NoteOn {
                    channel: 0,
                    note: 60,
                    velocity: 100,
                    duration_ms: None,
                },
                platform_core::MusicalEvent::Cc {
                    channel: 0,
                    controller: 74,
                    value: 50,
                },
            ],
            emitted_events: vec![],
            mapped_intents: vec![activate.clone()],
            event_intents: vec![
                Some(activate.clone()),
                Some(activate.clone()),
                Some(activate.clone()),
                Some(activate.clone()),
                Some(activate),
            ],
            live_tiles: Vec::new(),
            waiting_offs: Vec::new(),
            model,
        })
        .unwrap();

    assert_eq!(
        audio_events(&messages),
        vec![
            platform_core::MusicalEvent::NoteOn {
                channel: 0,
                note: 60,
                velocity: 100,
                duration_ms: Some(150),
            },
            platform_core::MusicalEvent::Cc {
                channel: 0,
                controller: 74,
                value: 40,
            },
            platform_core::MusicalEvent::Cc {
                channel: 0,
                controller: 74,
                value: 50,
            },
        ]
    );
}

#[test]
pub(crate) fn the_louder_of_two_hits_on_one_tick_wins() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    let activate = intent(platform_core::TileTriggerKind::Activate);
    let model = runner.active_engine().model().unwrap();
    let messages = runner
        .messages_with_input_result(platform_core::NativeInputResult {
            events: vec![
                platform_core::MusicalEvent::NoteOn {
                    channel: 0,
                    note: 60,
                    velocity: 50,
                    duration_ms: None,
                },
                platform_core::MusicalEvent::NoteOn {
                    channel: 0,
                    note: 60,
                    velocity: 100,
                    duration_ms: None,
                },
            ],
            emitted_events: vec![],
            mapped_intents: vec![activate.clone(), activate.clone()],
            event_intents: vec![Some(activate.clone()), Some(activate)],
            live_tiles: Vec::new(),
            waiting_offs: Vec::new(),
            model,
        })
        .unwrap();

    assert_eq!(
        note_ons(&audio_events(&messages)),
        vec![(0, 60, 100, Some(150))]
    );
}
