use super::*;

#[derive(Clone, Copy, Debug)]
enum Route {
    Synth,
    Sample,
    Midi,
}

fn runner_with_routes(target: Route, other: Route) -> NativeRunner {
    let mut runner = NativeRunner::new(NativeRunnerConfig {
        behavior_id: "keys".into(),
        ..NativeRunnerConfig::default()
    })
    .unwrap();
    runner.transport.transport = RuntimeTransportState::Playing;
    configure_route(&mut runner, 0, target);
    configure_route(&mut runner, 1, other);
    runner.test_set_midi_enabled(matches!(target, Route::Midi) || matches!(other, Route::Midi));
    runner.sync_engine_runtime_config();
    runner
}

fn configure_route(runner: &mut NativeRunner, layer: usize, route: Route) {
    let mut instrument = NativeInstrumentSlot::new(layer);
    instrument.note_behavior = NoteBehavior::Hold;
    match route {
        Route::Synth => {}
        Route::Sample => {
            instrument.kind = InstrumentType::Sampler;
            instrument.sample_assignments = vec![NativeSampleAssignment {
                x: 2,
                y: 3,
                sample_slot: 4,
                level: None,
                tune_semis: 0,
                tune_cents: 0,
            }];
        }
        Route::Midi => {
            instrument.kind = InstrumentType::Midi;
            instrument.midi_enabled = true;
            instrument.midi_channel = (layer + 3) as u8;
        }
    }
    runner.instruments[layer] = instrument;
    runner.layers[layer].link.activate.slot = layer;
    runner.layers[layer].link.note_preview = true;
}

/// Picks `layer` through an internal call, not device input: these replays hold a tile on each
/// layer at once, a state the device reaches no other way, since a Fn layer select would let the
/// other layer's held tile go.
fn select_layer(runner: &mut NativeRunner, layer: usize) {
    runner.select_active_layer(layer).unwrap();
}

fn press_note(runner: &mut NativeRunner, x: usize, y: usize) -> Vec<RunnerMessage> {
    device_input(runner, json!({ "type": "grid_press", "x": x, "y": y }))
}

fn disable_layer(runner: &mut NativeRunner, layer: usize) -> Vec<RunnerMessage> {
    let mut messages = device_input(runner, json!({ "type": "button_shift", "pressed": true }));
    messages.extend(device_input(
        runner,
        json!({ "type": "button_fn", "pressed": true }),
    ));
    messages.extend(device_input(
        runner,
        json!({ "type": "grid_press", "x": 0, "y": layer }),
    ));
    messages.extend(device_input(
        runner,
        json!({ "type": "button_fn", "pressed": false }),
    ));
    messages.extend(device_input(
        runner,
        json!({ "type": "button_shift", "pressed": false }),
    ));
    messages
}

fn note_key(event: &MusicalEvent) -> Option<(u8, u8)> {
    match event {
        MusicalEvent::NoteOn { channel, note, .. } | MusicalEvent::NoteOff { channel, note } => {
            Some((*channel, *note))
        }
        MusicalEvent::Cc { .. } => None,
    }
}

fn note_ons(messages: &[RunnerMessage], midi: bool) -> Vec<(u8, u8)> {
    routed_events(messages, midi)
        .iter()
        .filter(|event| matches!(event, MusicalEvent::NoteOn { .. }))
        .filter_map(note_key)
        .collect()
}

fn note_offs(messages: &[RunnerMessage], midi: bool) -> Vec<MusicalEvent> {
    routed_events(messages, midi)
        .into_iter()
        .filter(|event| matches!(event, MusicalEvent::NoteOff { .. }))
        .collect()
}

#[test]
pub(crate) fn physical_layer_gate_replay_releases_only_target_and_reopens_cleanly() {
    for (target, other) in [
        (Route::Synth, Route::Midi),
        (Route::Sample, Route::Midi),
        (Route::Midi, Route::Synth),
    ] {
        let mut runner = runner_with_routes(target, other);
        let target_midi = matches!(target, Route::Midi);
        let other_midi = matches!(other, Route::Midi);

        select_layer(&mut runner, 0);
        let target_pressed = press_note(&mut runner, 2, 3);
        let target_notes = note_ons(&target_pressed, target_midi);
        assert_eq!(target_notes.len(), 1);
        let target_note = target_notes[0];
        select_layer(&mut runner, 1);
        let other_pressed = press_note(&mut runner, 2, 3);
        assert_eq!(note_ons(&other_pressed, other_midi).len(), 1);
        select_layer(&mut runner, 0);

        let disabled = disable_layer(&mut runner, 0);
        assert_eq!(
            note_offs(&disabled, target_midi),
            vec![MusicalEvent::NoteOff {
                channel: target_note.0,
                note: target_note.1,
            }]
        );
        assert!(note_offs(&disabled, other_midi).is_empty());

        let target_admission = if matches!(target, Route::Sample) {
            (2, 3)
        } else {
            (3, 4)
        };
        let fingers = press_note(&mut runner, target_admission.0, target_admission.1);
        assert_eq!(
            note_ons(&fingers, target_midi).len(),
            1,
            "a finger plays through the gate"
        );
        let other_admission = {
            select_layer(&mut runner, 1);
            let messages = press_note(&mut runner, 3, 4);
            select_layer(&mut runner, 0);
            messages
        };
        assert_eq!(note_ons(&other_admission, other_midi).len(), 1);

        runner.apply_trigger_gate_mode_to_layer(0, TriggerProbabilityMode::Zero);
        let repeated_disable = runner.messages_with_snapshot().unwrap();
        assert!(note_offs(&repeated_disable, target_midi).is_empty());
        assert!(note_offs(&repeated_disable, other_midi).is_empty());

        let reenabled = disable_layer(&mut runner, 0);
        assert!(routed_events(&reenabled, target_midi).is_empty());
        assert!(routed_events(&reenabled, other_midi).is_empty());

        let admitted = press_note(&mut runner, target_admission.0, target_admission.1);
        assert_eq!(note_ons(&admitted, target_midi).len(), 1);
    }
}

#[test]
pub(crate) fn physical_layer_gate_replay_cancels_delayed_target_without_note_off() {
    for (target, other) in [
        (Route::Synth, Route::Midi),
        (Route::Sample, Route::Midi),
        (Route::Midi, Route::Synth),
    ] {
        let mut runner = runner_with_routes(target, other);
        runner.layers[0].link.stamp_every_tile("1/2", 0);
        let target_midi = matches!(target, Route::Midi);
        let other_midi = matches!(other, Route::Midi);

        select_layer(&mut runner, 0);
        let delayed = layer_event(
            &mut runner,
            0,
            (2, 3),
            platform_core::TileTriggerKind::Activate,
        );
        assert!(routed_events(&delayed, target_midi).is_empty());
        assert!(!runner.delayed_link_events[0].is_empty());

        select_layer(&mut runner, 1);
        let other_pressed = press_note(&mut runner, 2, 3);
        assert_eq!(note_ons(&other_pressed, other_midi).len(), 1);
        select_layer(&mut runner, 0);
        let disabled = disable_layer(&mut runner, 0);

        assert!(routed_events(&disabled, target_midi).is_empty());
        assert!(note_offs(&disabled, other_midi).is_empty());
        assert!(runner.delayed_link_events[0].is_empty());
    }
}

fn press_trigger_gate_page_tile(runner: &mut NativeRunner, x: usize, y: usize) {
    for button in ["button_shift", "button_fn"] {
        device_input(runner, json!({ "type": button, "pressed": true }));
    }
    grid_tap(runner, GRID_WIDTH - 1, 4);
    for button in ["button_fn", "button_shift"] {
        device_input(runner, json!({ "type": button, "pressed": false }));
    }
    assert_eq!(
        runner.active_play_mode,
        ActivePlayMode::Page(PlayMode::TriggerGate)
    );
    grid_tap(runner, x, y);
}

#[test]
fn a_grid_gate_stays_closed_through_a_later_link_edit_and_is_saved() {
    let mut runner = runner_with_routes(Route::Synth, Route::Synth);
    let mode_key = "layers.0.link.triggerProbabilityMode";
    let note_offs_key = "layers.0.link.triggerProbabilityNoteOffs";

    runner.mark_config_clean();
    press_trigger_gate_page_tile(&mut runner, 0, 0);
    assert_eq!(
        runner.layers[0].link.trigger_probability_mode,
        TriggerProbabilityMode::Zero
    );
    assert!(
        runner.config_dirty,
        "a Trigger Gate page press is a patch edit"
    );
    assert_eq!(runner.menu.value_for_key(mode_key).as_deref(), Some("zero"));
    runner.edit_menu_key(note_offs_key, 1).unwrap();
    assert_eq!(
        runner.layers[0].link.trigger_probability_mode,
        TriggerProbabilityMode::Zero
    );

    runner.apply_trigger_gate_mode_to_layer(0, TriggerProbabilityMode::Custom);
    disable_layer(&mut runner, 0);
    disable_layer(&mut runner, 0);
    assert_eq!(
        runner.menu.value_for_key(mode_key).as_deref(),
        Some("custom")
    );
    runner.edit_menu_key(note_offs_key, -1).unwrap();
    assert_eq!(
        runner.layers[0].link.trigger_probability_mode,
        TriggerProbabilityMode::Custom
    );
}
