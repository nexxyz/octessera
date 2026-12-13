use super::*;

fn scanning_runner(scan_unit: &str, scanned_slot: usize) -> NativeRunner {
    let mut runner = NativeRunner::new(NativeRunnerConfig {
        behavior_id: "sequencer".into(),
        ..NativeRunnerConfig::default()
    })
    .unwrap();
    configure_active_scan(&mut runner, scan_unit, scanned_slot);
    runner
}

fn configure_active_scan(runner: &mut NativeRunner, scan_unit: &str, scanned_slot: usize) {
    let layer = &mut runner.layers[runner.active_layer_index].link;
    layer.scan_mode = ScanMode::Scanning;
    layer.scan_axis = ScanAxis::Rows;
    layer.scan_unit = scan_unit.into();
    layer.scan_sections = 1;
    layer.activate.slot = scanned_slot;
    layer.stable.slot = scanned_slot;
    scan_every_lit_step(layer);
    layer.note_preview = false;
    runner.refresh_active_mapping_config();
    runner.refresh_active_interpretation_profile();
}

fn add_tile(runner: &mut NativeRunner, x: usize, y: usize) {
    device_input(runner, json!({ "type": "grid_press", "x": x, "y": y }));
}

fn arm_boundary(runner: &mut NativeRunner, current_ppqn_pulse: u64) {
    runner.test_set_midi_enabled(true);
    runner.transport.sync_source = SyncSource::External;
    runner.midi.clock_in_enabled = true;
    runner.transport.transport = RuntimeTransportState::Playing;
    runner.transport.current_ppqn_pulse = current_ppqn_pulse;
    runner.transport.pending_resync = true;
}

fn clock(runner: &mut NativeRunner, pulses: u32) -> Vec<RunnerMessage> {
    runner
        .send(HostMessage::MidiRealtimeClock {
            pulses,
            arrival: None,
        })
        .unwrap()
}

fn lane_events(messages: &[RunnerMessage], midi: bool) -> Vec<platform_core::MusicalEvent> {
    messages
        .iter()
        .filter_map(|message| match (midi, message) {
            (false, RunnerMessage::MusicalEvents { events })
            | (true, RunnerMessage::MidiEvents { events }) => Some(events.as_slice()),
            _ => None,
        })
        .flatten()
        .cloned()
        .collect()
}

fn routed_events(messages: &[RunnerMessage]) -> Vec<(bool, platform_core::MusicalEvent)> {
    messages
        .iter()
        .flat_map(|message| match message {
            RunnerMessage::MusicalEvents { events } => events
                .iter()
                .cloned()
                .map(|event| (false, event))
                .collect::<Vec<_>>(),
            RunnerMessage::MidiEvents { events } => events
                .iter()
                .cloned()
                .map(|event| (true, event))
                .collect::<Vec<_>>(),
            _ => Vec::new(),
        })
        .collect()
}

fn state_signature(runner: &NativeRunner) -> (u64, Vec<u64>, Vec<u32>, bool) {
    (
        runner.transport.current_ppqn_pulse,
        runner.transport.layer_ticks.clone(),
        runner.transport.layer_pulse_accumulators.clone(),
        runner.transport.pending_resync,
    )
}

fn prepared_boundary_runner(current_ppqn_pulse: u64) -> NativeRunner {
    let mut runner = scanning_runner("1/16", 0);
    add_tile(&mut runner, 0, 0);
    arm_boundary(&mut runner, current_ppqn_pulse);
    runner.prime_layer_origins();
    runner
}

#[test]
fn external_resync_batching_matches_single_clocks_at_and_across_boundary() {
    let mut batched = prepared_boundary_runner(95);
    let batched_messages = clock(&mut batched, 2);
    let mut partitioned = prepared_boundary_runner(95);
    let mut partitioned_messages = clock(&mut partitioned, 1);
    partitioned_messages.extend(clock(&mut partitioned, 1));
    assert_eq!(
        routed_events(&batched_messages),
        routed_events(&partitioned_messages)
    );
    assert_eq!(state_signature(&batched), state_signature(&partitioned));

    let mut crossed_batched = prepared_boundary_runner(94);
    let crossed_batched_messages = clock(&mut crossed_batched, 3);
    let mut crossed_partitioned = prepared_boundary_runner(94);
    let mut crossed_partitioned_messages = clock(&mut crossed_partitioned, 1);
    crossed_partitioned_messages.extend(clock(&mut crossed_partitioned, 1));
    crossed_partitioned_messages.extend(clock(&mut crossed_partitioned, 1));
    assert_eq!(
        routed_events(&crossed_batched_messages),
        routed_events(&crossed_partitioned_messages)
    );
    assert_eq!(
        state_signature(&crossed_batched),
        state_signature(&crossed_partitioned)
    );
}

fn dual_scanning_runner() -> NativeRunner {
    let mut runner = NativeRunner::new(NativeRunnerConfig {
        behavior_id: "sequencer".into(),
        ..NativeRunnerConfig::default()
    })
    .unwrap();
    runner.select_layer_behavior(1, "sequencer").unwrap();
    runner.instruments[0].note_behavior = NoteBehavior::Hold;
    runner.instruments[1].kind = InstrumentType::Midi;
    runner.instruments[1].midi_enabled = true;
    runner.instruments[1].midi_channel = 1;
    runner.instruments[1].note_behavior = NoteBehavior::Hold;
    runner.select_active_layer(1).unwrap();
    configure_active_scan(&mut runner, "1/8", 1);
    add_tile(&mut runner, 0, 0);
    runner.select_active_layer(0).unwrap();
    configure_active_scan(&mut runner, "1/16", 0);
    add_tile(&mut runner, 0, 0);
    runner.sync_engine_runtime_config();
    runner.transport.transport = RuntimeTransportState::Playing;
    runner
}

#[test]
fn active_and_inactive_sequencer_ticks_follow_their_own_trigger_probability_maps() {
    for (blocked_layer, audio_ons, midi_ons) in [(0, 0, 1), (1, 1, 0)] {
        let mut runner = dual_scanning_runner();
        for layer in 0..2 {
            let state = if layer == blocked_layer {
                TileProbability::Zero
            } else {
                TileProbability::Full
            };
            runner.layers[layer].link.trigger_probability_mode = TriggerProbabilityMode::Custom;
            runner.layers[layer].trigger_probability_map.fill(state);
        }
        runner.prime_layer_origins();
        let mut events = runner.advance_due_layer_ticks().unwrap();
        runner.sound_keys(&mut events);
        let note_ons = |lane: &[platform_core::MusicalEvent]| {
            lane.iter()
                .filter(|event| matches!(event, platform_core::MusicalEvent::NoteOn { .. }))
                .count()
        };
        assert_eq!(
            note_ons(&events.audio),
            audio_ons,
            "blocked layer {blocked_layer}"
        );
        assert_eq!(
            note_ons(&events.midi),
            midi_ons,
            "blocked layer {blocked_layer}"
        );
    }
}

#[test]
fn active_and_inactive_sequencers_emit_origin_ticks_after_releasing_their_held_keys() {
    let mut runner = dual_scanning_runner();
    runner.prime_layer_origins();
    let mut old_events = runner.advance_due_layer_ticks().unwrap();
    runner.sound_keys(&mut old_events);
    assert_eq!(
        old_events
            .audio
            .iter()
            .filter(|event| matches!(event, platform_core::MusicalEvent::NoteOn { .. }))
            .count(),
        1
    );
    assert_eq!(
        old_events
            .midi
            .iter()
            .filter(|event| matches!(event, platform_core::MusicalEvent::NoteOn { .. }))
            .count(),
        1
    );

    arm_boundary(&mut runner, 95);
    let messages = clock(&mut runner, 1);
    let audio = lane_events(&messages, false);
    let midi = lane_events(&messages, true);
    assert_eq!(runner.transport.current_ppqn_pulse, 0);
    assert_eq!(runner.transport.layer_ticks[0], 1);
    assert_eq!(runner.transport.layer_ticks[1], 1);
    assert_eq!(runner.transport.layer_pulse_accumulators[0], 0);
    assert_eq!(runner.transport.layer_pulse_accumulators[1], 0);
    assert_eq!(audio.len(), 2);
    assert_eq!(midi.len(), 2);
    assert!(matches!(
        audio[0],
        platform_core::MusicalEvent::NoteOff { .. }
    ));
    assert!(matches!(
        midi[0],
        platform_core::MusicalEvent::NoteOff { .. }
    ));
    let (audio_channel, audio_note) = match audio[1] {
        platform_core::MusicalEvent::NoteOn {
            channel,
            note,
            duration_ms: None,
            ..
        } => (channel, note),
        _ => panic!("expected internal origin NoteOn"),
    };
    let (midi_channel, midi_note) = match midi[1] {
        platform_core::MusicalEvent::NoteOn {
            channel,
            note,
            duration_ms: None,
            ..
        } => (channel, note),
        _ => panic!("expected MIDI origin NoteOn"),
    };
    assert_eq!(audio_note, midi_note);
    assert!(matches!(
        audio[0],
        platform_core::MusicalEvent::NoteOff { channel, note }
            if channel == audio_channel && note == audio_note
    ));
    assert!(matches!(
        midi[0],
        platform_core::MusicalEvent::NoteOff { channel, note }
            if channel == midi_channel && note == midi_note
    ));
    assert_eq!(runner.held_keys.held_count(), 2);
}

#[test]
fn muted_sequencer_consumes_origin_tick_without_events() {
    let mut runner = scanning_runner("1/16", 0);
    add_tile(&mut runner, 0, 0);
    runner.layers[0].link.trigger_probability_mode = TriggerProbabilityMode::Zero;
    arm_boundary(&mut runner, 95);
    runner.prime_layer_origins();

    let messages = clock(&mut runner, 1);

    assert!(routed_events(&messages).is_empty());
    assert_eq!(runner.transport.current_ppqn_pulse, 0);
    assert_eq!(runner.transport.layer_ticks[0], 1);
    assert_eq!(runner.transport.layer_ticks[runner.active_layer_index], 1);
    assert_eq!(runner.transport.layer_pulse_accumulators[0], 0);
}

#[test]
fn external_resync_clears_old_link_and_arp_state_but_keeps_new_origin_delay() {
    let mut runner = scanning_runner("1/16", 0);
    runner.instruments[0].note_behavior = NoteBehavior::Hold;
    runner.sync_engine_runtime_config();
    runner.layers[0].link.stamp_every_tile("1/2", 0);
    runner.layers[0].link.arp.mode = ArpMode::Direct;
    queue_half_step(
        &mut runner,
        0,
        RoutedMusicalEvents {
            keys: vec![crate::native_runner::held_keys::KeyEvent::Press(arp_key(
                0, 99,
            ))],
            ..RoutedMusicalEvents::default()
        },
    );
    add_tile(&mut runner, 0, 0);
    put_arp_key(&mut runner, 0, 0, 99);
    arm_boundary(&mut runner, 95);
    runner.prime_layer_origins();

    let messages = clock(&mut runner, 1);

    assert!(routed_events(&messages).is_empty());
    assert_eq!(runner.delayed_link_events[0].len(), 1);
    let origin_step = runner.layer_step_span(0).unwrap();
    let half_step = origin_step.hits(link_delay("1/2"), 0).next();
    assert_eq!(Some(runner.delayed_link_events[0][0].due), half_step);
    assert!(!runner.delayed_link_events[0][0]
        .events
        .presses()
        .any(|press| press.pitch == 99));
    assert!(arp_pool_keys(&runner, 0)
        .iter()
        .all(|(_, pitch)| *pitch != 99));
}

/// Play and a resync prime a pattern like a Sequencer: its origin step plays the grid of the
/// boundary, unchanged, so nothing sounds; quantized Keys and Life get no zero-elapsed tick.
#[test]
fn resync_ticks_a_pattern_at_the_boundary_but_not_quantized_keys_or_life() {
    for (behavior_id, behavior_config) in [
        ("weave", Value::Null),
        ("keys", json!({ "quantize": "step" })),
        ("life", Value::Null),
    ] {
        let mut runner = NativeRunner::new(NativeRunnerConfig {
            behavior_id: behavior_id.into(),
            behavior_config,
            ..NativeRunnerConfig::default()
        })
        .unwrap();
        if behavior_id == "keys" {
            let engine = &mut runner.layers[runner.active_layer_index].engine;
            engine.set_step_phase(platform_core::StepPhase::FirstHalf);
            engine
                .on_input(DeviceInput::GridPress { x: 0, y: 0 })
                .unwrap();
        }
        arm_boundary(&mut runner, 95);

        let messages = clock(&mut runner, 1);

        let primed = u64::from(behavior_id == "weave");
        assert!(routed_events(&messages).is_empty(), "{behavior_id}");
        assert_eq!(runner.transport.layer_ticks[0], primed, "{behavior_id}");
        assert_eq!(
            runner.transport.layer_pulse_accumulators[0], 0,
            "{behavior_id}"
        );
        match runner.active_engine().state() {
            platform_core::NativeBehaviorState::Pattern(state) => assert_eq!(state.phase, 1),
            platform_core::NativeBehaviorState::Keys(state) => {
                assert!(state.tiles.iter().all(|tile| !tile));
                assert!(state.held_tiles[platform_core::grid_index(0, 0)]);
            }
            platform_core::NativeBehaviorState::Life(state) => assert_eq!(state.tick_counter, 0),
            state => panic!("unexpected state for {behavior_id}: {state:?}"),
        }
    }
}

#[test]
fn resync_plays_the_looper_step_one_at_the_boundary() {
    let mut runner = NativeRunner::new(NativeRunnerConfig {
        behavior_id: "looper".into(),
        behavior_config: json!({ "mode": "overdub", "lengthSteps": 2 }),
        ..NativeRunnerConfig::default()
    })
    .unwrap();
    add_tile(&mut runner, 0, 0);
    device_input(
        &mut runner,
        json!({ "type": "grid_release", "x": 0, "y": 0 }),
    );
    arm_boundary(&mut runner, 95);

    let messages = clock(&mut runner, 1);

    assert!(routed_events(&messages)
        .iter()
        .any(|(_, event)| matches!(event, platform_core::MusicalEvent::NoteOn { .. })));
    assert_eq!(runner.transport.layer_ticks[0], 1);
    match runner.active_engine().state() {
        platform_core::NativeBehaviorState::Looper(state) => assert_eq!(state.step_index, 1),
        state => panic!("unexpected state: {state:?}"),
    }
}

/// A resync armed with Shift + Play while an external Start still waits for its downbeat lands
/// on that downbeat, which starts the bar already: the run then plays as the Start alone does,
/// with no second rewind a bar later.
#[test]
fn a_resync_armed_before_a_starts_downbeat_lands_on_it() {
    let runs = [false, true].map(|armed| {
        let mut runner = prepared_boundary_runner(40);
        runner.transport.pending_resync = false;
        let _ = runner.send(HostMessage::MidiRealtimeStart).unwrap();
        assert!(runner.transport.awaiting_external_downbeat);
        if armed {
            for (button, pressed) in [("button_shift", true), ("button_s", true)] {
                device_input(&mut runner, json!({ "type": button, "pressed": pressed }));
            }
            device_input(
                &mut runner,
                json!({ "type": "button_shift", "pressed": false }),
            );
            assert!(runner.transport.pending_resync);
        }
        let mut heard = routed_events(&clock(&mut runner, 1));
        assert!(!runner.transport.pending_resync, "armed: {armed}");
        assert_eq!(runner.transport.current_ppqn_pulse, 0, "armed: {armed}");
        for _ in 0..2 * 96 {
            heard.extend(routed_events(&clock(&mut runner, 1)));
        }
        assert_eq!(runner.transport.current_ppqn_pulse, 192, "armed: {armed}");
        (heard, state_signature(&runner))
    });
    assert_eq!(runs[0], runs[1]);
}
