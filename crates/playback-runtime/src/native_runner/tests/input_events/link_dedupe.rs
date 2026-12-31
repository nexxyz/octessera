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
        intensity: platform_core::DEFAULT_TILE_INTENSITY,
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
    let payload: Value = crate::pi_default_config();
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.apply_config_payload(payload).unwrap();
    runner.test_set_midi_enabled(true);
    let first = runner.send(HostMessage::MidiRealtimeStart).unwrap();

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
    let payload: Value = crate::pi_default_config();
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.apply_config_payload(payload).unwrap();
    runner.test_set_midi_enabled(true);
    let mut messages = runner.send(HostMessage::MidiRealtimeStart).unwrap();
    messages.extend(internal_pulses(&mut runner, 23));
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
    let messages = runner
        .routed_outside_step_messages(
            0,
            vec![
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
            &[
                Some(activate.clone()),
                Some(activate),
                Some(deactivate),
                Some(intent(platform_core::TileTriggerKind::Activate)),
            ],
        )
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
    runner.layers[1].link.activate.slot = 0;
    runner.layers[1].link.deactivate.slot = 0;
    runner.transport.layer_algorithm_step_pulses[0] = 12;
    runner.transport.layer_algorithm_step_pulses[1] = 12;
    runner.layers[1].link.note_preview = true;
    runner.refresh_all_layer_links();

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
    let messages = runner
        .routed_outside_step_messages(
            0,
            vec![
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
            &[Some(activate.clone()), Some(activate)],
        )
        .unwrap();
    let midi = messages
        .iter()
        .find_map(|message| match message {
            RunnerMessage::MidiEvents { events } => Some(note_ons(events)),
            _ => None,
        })
        .unwrap();

    // Velocity 100 at the triggers' 100 of the base 96.
    assert_eq!(midi, vec![(3, 60, 104, Some(150))]);
}

/// How many hits sound when the presses of `layer_pads` (a layer and a pad in grid row 3) land at
/// one instant on a `kind` in `note_behavior` whose pads all have one sound.
fn struck_together(
    (kind, note_behavior): (InstrumentType, NoteBehavior),
    layer_pads: [(usize, usize); 2],
) -> usize {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.instruments[0].kind = kind;
    runner.instruments[0].note_behavior = note_behavior;
    for x in 0..8 {
        match kind {
            InstrumentType::Drum => runner.handle_drum_assignment_grid_press(0, 2, x, 3),
            _ => runner.handle_sample_assignment_grid_press(0, 2, x, 3),
        }
    }
    let mut together = RoutedMusicalEvents::default();
    for (layer, x) in layer_pads {
        let press = platform_core::TileTriggerIntent {
            x,
            ..intent(platform_core::TileTriggerKind::Activate)
        };
        let events = vec![platform_core::MusicalEvent::NoteOn {
            channel: 0,
            note: 60,
            velocity: 96,
            duration_ms: None,
        }];
        let input = crate::native_runner::algorithm::LinkRoutingInput {
            events,
            event_intents: &[Some(press)],
            transpose_offset: 0,
        };
        together.extend(runner.route_outside_step(layer, input).unwrap());
    }
    let messages = runner.messages_with_routed_events(together).unwrap();
    pad_hit_ons(&messages).len()
}

/// One pad struck twice at one instant sounds once, but by two layers on a Drum twice; two pads
/// with one sound both sound, but in one grid row of a Hold Sampler they are one key, struck once.
#[test]
fn one_pad_struck_twice_at_once_sounds_once() {
    let drum = (InstrumentType::Drum, NoteBehavior::Oneshot);
    let one_shot = (InstrumentType::Sampler, NoteBehavior::Oneshot);
    let hold = (InstrumentType::Sampler, NoteBehavior::Hold);
    for (played, hits) in [
        ([(0, 2), (0, 2)], [1, 1, 1]),
        ([(0, 2), (0, 4)], [2, 2, 1]),
        ([(0, 2), (1, 2)], [2, 1, 1]),
    ] {
        let heard = [drum, one_shot, hold].map(|on| struck_together(on, played));
        assert_eq!(
            heard, hits,
            "{played:?} on a Drum, a One-Shot and a Hold Sampler"
        );
    }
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
    runner.layers[0].link.stamp_every_tile("0", 1);
    let activate = intent(platform_core::TileTriggerKind::Activate);
    let immediate = runner
        .route_outside_step(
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
    *runner.layers[0]
        .link
        .lane_mut(ModulationAxis::X, LaneKind::Velocity) = NativeValueLane {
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

/// A note-off of a key that comes after a press of it on one tick plays before the loudest press,
/// which sounds whole in its own place; the quieter press leaves.
#[test]
pub(crate) fn a_note_off_after_a_press_of_its_key_on_one_tick_plays_before_the_loudest_press() {
    use crate::native_runner::held_keys::KeyEvent;
    use crate::native_runner::tick_keys::{dedupe_note_ons, releases_before_presses};
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    let activate = intent(platform_core::TileTriggerKind::Activate);
    let intents = vec![Some(activate); 3];
    let routed = runner
        .route_outside_step(
            0,
            crate::native_runner::algorithm::LinkRoutingInput {
                events: vec![
                    platform_core::MusicalEvent::NoteOn {
                        channel: 0,
                        note: 60,
                        velocity: 50,
                        duration_ms: None,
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
                ],
                event_intents: &intents,
                transpose_offset: 0,
            },
        )
        .unwrap();
    let mut ordered = RoutedMusicalEvents {
        keys: routed.keys.clone(),
        ..RoutedMusicalEvents::default()
    };
    releases_before_presses(&mut ordered.keys);
    dedupe_note_ons(&mut ordered, &runner.instruments);
    let order: Vec<_> = ordered
        .keys
        .iter()
        .map(|key| match key {
            KeyEvent::Release(release, _) => format!("off {}", release.note),
            KeyEvent::Press(press, Some(sound)) => {
                format!("on {} v{}", press.note, sound.velocity())
            }
            other => format!("{other:?}"),
        })
        .collect();
    assert_eq!(order, ["off 60", "on 60 v100"]);
    let messages = runner.messages_with_routed_events(routed).unwrap();

    assert_eq!(
        audio_events(&messages),
        vec![platform_core::MusicalEvent::NoteOn {
            channel: 0,
            note: 60,
            velocity: 100,
            duration_ms: Some(150),
        },]
    );
}

#[test]
pub(crate) fn the_louder_of_two_hits_on_one_tick_wins() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    let activate = intent(platform_core::TileTriggerKind::Activate);
    let messages = runner
        .routed_outside_step_messages(
            0,
            vec![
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
            &[Some(activate.clone()), Some(activate)],
        )
        .unwrap();

    assert_eq!(
        note_ons(&audio_events(&messages)),
        vec![(0, 60, 100, Some(150))]
    );
}

/// Two pads in one grid row play one Link note, but each its own drum note.
#[test]
fn two_pads_of_one_grid_row_both_sound_at_once() {
    use crate::native_runner::modulation::tile_routing::routed_tile_events;
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.instruments[0].kind = InstrumentType::MidiDrum;
    runner.instruments[0].midi_drum.settings.enabled = true;
    for (x, note) in [(1, 36), (4, 42)] {
        runner.instruments[0].midi_drum.settings.pad_note = note;
        runner.handle_midi_drum_assignment_grid_press(0, x, 2);
    }
    let note = MusicalEvent::NoteOn {
        channel: 0,
        note: 60,
        velocity: 96,
        duration_ms: None,
    };
    let intents = [1, 4].map(|x| crate::native_runner::tests::drum_routing::intent(x, 2));
    let events = vec![note.clone(), note];
    let mut routed = routed_tile_events(events, &intents, &runner.instruments, None, 0);
    runner.play_landed_keys(&mut routed);
    let sent = routed.midi.iter().filter_map(|event| match event {
        MusicalEvent::NoteOn { note, .. } => Some(*note),
        _ => None,
    });
    assert_eq!(sent.collect::<Vec<_>>(), [36, 42]);
}
