use super::*;
use crate::native_menu::PlatformAction;

/// Stop ends the notes of fingers still down on two layers on their routes; a finger-up then ends
/// nothing.
#[test]
pub(crate) fn transport_stop_ends_held_fingers_on_their_routes_and_finger_ups_end_nothing() {
    let mut runner = NativeRunner::new(NativeRunnerConfig {
        behavior_id: "keys".into(),
        ..NativeRunnerConfig::default()
    })
    .unwrap();
    runner.test_set_midi_enabled(true);
    runner.instruments[0].note_behavior = NoteBehavior::Hold;
    runner.instruments[1].note_behavior = NoteBehavior::Hold;
    runner.instruments[1].kind = InstrumentType::Midi;
    runner.instruments[1].midi_enabled = true;
    runner.instruments[1].midi_channel = 3;
    runner.layers[1].link.note_preview = true;
    runner.layers[1].link.activate.slot = 1;
    runner.select_layer_behavior(1, "keys").unwrap();

    let active_press = device_input(&mut runner, json!({ "type": "grid_press", "x": 2, "y": 3 }));
    assert!(active_press.iter().any(|message| matches!(
        message,
        RunnerMessage::MusicalEvents { events }
            if events.iter().any(|event| matches!(
                event,
                MusicalEvent::NoteOn { duration_ms: None, .. }
            ))
    )));

    runner.select_active_layer(1).unwrap();
    let inactive_press = device_input(&mut runner, json!({ "type": "grid_press", "x": 2, "y": 3 }));
    assert!(inactive_press.iter().any(|message| matches!(
        message,
        RunnerMessage::MidiEvents { events }
            if events.iter().any(|event| matches!(
                event,
                MusicalEvent::NoteOn { channel: 2, duration_ms: None, .. }
            ))
    )));

    let stopped = runner.send(HostMessage::TransportStop).unwrap();
    assert!(stopped.iter().any(|message| matches!(
        message,
        RunnerMessage::MusicalEvents { events }
            if events.iter().any(|event| matches!(event, MusicalEvent::NoteOff { channel: 0, .. }))
    )));
    assert!(stopped.iter().any(|message| matches!(
        message,
        RunnerMessage::MidiEvents { events }
            if events.iter().any(|event| matches!(event, MusicalEvent::NoteOff { channel: 2, .. }))
    )));
    assert_eq!(runner.held_keys.held_count(), 0);
    let released = device_input(
        &mut runner,
        json!({ "type": "grid_release", "x": 2, "y": 3 }),
    );
    assert!(!released.iter().any(|message| matches!(
        message,
        RunnerMessage::MusicalEvents { events } | RunnerMessage::MidiEvents { events }
            if events.iter().any(|event| matches!(event, MusicalEvent::NoteOff { .. }))
    )));
}

#[test]
pub(crate) fn pause_continue_and_manual_single_step_preserve_phase_but_stop_start_restarts_it() {
    let mut runner = NativeRunner::new(NativeRunnerConfig {
        behavior_id: "sequencer".into(),
        ..NativeRunnerConfig::default()
    })
    .unwrap();
    runner.test_set_midi_enabled(true);
    runner.layers[0].link.scan_mode = ScanMode::Scanning;
    runner.layers[0].link.scan_axis = ScanAxis::Rows;
    runner.layers[0].link.scan_unit = "1/16".into();
    scan_every_lit_step(&mut runner.layers[0].link);
    runner.refresh_active_interpretation_profile();
    runner.transport.transport = RuntimeTransportState::Paused;
    runner.display.ui.fn_held = true;

    device_input(
        &mut runner,
        json!({ "type": "encoder_turn", "delta": 1, "id": "main" }),
    );
    assert_eq!(runner.transport.layer_ticks[runner.active_layer_index], 1);
    assert_eq!(runner.transport.transport, RuntimeTransportState::Paused);

    runner.display.ui.fn_held = false;
    device_input(&mut runner, json!({ "type": "button_s", "pressed": true }));
    assert_eq!(runner.transport.transport, RuntimeTransportState::Playing);
    assert_eq!(runner.transport.layer_ticks[runner.active_layer_index], 1);

    runner.send(HostMessage::MidiRealtimeStop).unwrap();
    assert_eq!(runner.transport.layer_ticks[runner.active_layer_index], 0);
    device_input(&mut runner, json!({ "type": "button_s", "pressed": true }));
    assert_eq!(runner.transport.transport, RuntimeTransportState::Playing);
    assert_eq!(
        runner.transport.layer_ticks[runner.active_layer_index], 1,
        "Play from stop sounds step 0 at once"
    );
}

#[test]
pub(crate) fn transport_origin_restarts_probability_rng_but_pause_continue_and_panic_do_not() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.test_set_midi_enabled(true);
    runner.send(HostMessage::MidiRealtimeStart).unwrap();
    runner.store_probability_rng(0, 42);

    device_input(&mut runner, json!({ "type": "button_s", "pressed": true }));
    device_input(&mut runner, json!({ "type": "button_s", "pressed": true }));
    assert_eq!(runner.probability_rng(0), 42);

    let panic = runner
        .execute_confirmed_action(NativeMenuAction::PlatformEffect(PlatformAction::MidiPanic))
        .unwrap();
    assert_eq!(panic, Some(RuntimePlatformEffect::MidiPanic));
    assert_eq!(runner.probability_rng(0), 42);

    runner.send(HostMessage::MidiRealtimeStop).unwrap();
    assert_ne!(runner.probability_rng(0), 42);
}

#[test]
pub(crate) fn external_clock_advances_only_while_enabled_and_playing() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.test_set_midi_enabled(true);
    runner.transport.sync_source = SyncSource::External;
    runner.transport.current_ppqn_pulse = 7;

    runner
        .send(HostMessage::MidiRealtimeClock {
            pulses: 3,
            arrival: None,
        })
        .unwrap();
    assert_eq!(runner.transport.current_ppqn_pulse, 7);

    runner.send(HostMessage::MidiRealtimeStart).unwrap();
    runner
        .send(HostMessage::MidiRealtimeClock {
            pulses: 3,
            arrival: None,
        })
        .unwrap();
    assert_eq!(
        runner.transport.current_ppqn_pulse, 2,
        "the first clock after Start is the downbeat, pulse 0"
    );

    device_input(&mut runner, json!({ "type": "button_s", "pressed": true }));
    runner
        .send(HostMessage::MidiRealtimeClock {
            pulses: 3,
            arrival: None,
        })
        .unwrap();
    assert_eq!(runner.transport.current_ppqn_pulse, 2);

    runner.send(HostMessage::MidiRealtimeContinue).unwrap();
    runner.test_set_midi_enabled(false);
    runner
        .send(HostMessage::MidiRealtimeClock {
            pulses: 3,
            arrival: None,
        })
        .unwrap();
    assert_eq!(runner.transport.current_ppqn_pulse, 2);

    runner.test_set_midi_enabled(true);
    runner.transport.sync_source = SyncSource::Internal;
    runner
        .send(HostMessage::MidiRealtimeClock {
            pulses: 3,
            arrival: None,
        })
        .unwrap();
    assert_eq!(runner.transport.current_ppqn_pulse, 2);
}

#[test]
pub(crate) fn pending_external_resync_waits_for_playable_clocks() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.test_set_midi_enabled(true);
    runner.transport.sync_source = SyncSource::External;
    runner.transport.current_ppqn_pulse = 95;
    runner.transport.pending_resync = true;

    runner
        .send(HostMessage::MidiRealtimeClock {
            pulses: 2,
            arrival: None,
        })
        .unwrap();
    assert_eq!(runner.transport.current_ppqn_pulse, 95);
    assert!(runner.transport.pending_resync);

    runner.transport.transport = RuntimeTransportState::Paused;
    runner
        .send(HostMessage::MidiRealtimeClock {
            pulses: 2,
            arrival: None,
        })
        .unwrap();
    assert_eq!(runner.transport.current_ppqn_pulse, 95);
    assert!(runner.transport.pending_resync);

    runner.transport.transport = RuntimeTransportState::Playing;
    runner
        .send(HostMessage::MidiRealtimeClock {
            pulses: 2,
            arrival: None,
        })
        .unwrap();
    assert_eq!(runner.transport.current_ppqn_pulse, 1);
    assert!(!runner.transport.pending_resync);
}

/// Play under external Sync waits for a clock, and says so when none can arrive.
#[test]
pub(crate) fn play_under_external_sync_warns_when_no_clock_can_arrive() {
    let toast = |runner: &NativeRunner| runner.display.toast.as_ref().map(|t| t.message.clone());
    let play = |runner: &mut NativeRunner| {
        runner.transport.sync_source = SyncSource::External;
        device_input(runner, json!({ "type": "button_s", "pressed": true }));
    };
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    play(&mut runner);
    assert_eq!(toast(&runner).as_deref(), Some("No clock: MIDI is off"));
    assert_eq!(runner.transport.transport, RuntimeTransportState::Playing);

    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.test_set_midi_enabled(true);
    play(&mut runner);
    assert_eq!(toast(&runner).as_deref(), Some("No clock: no MIDI In"));

    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.test_set_midi_enabled(true);
    runner.midi.input_id = Some("keys".into());
    play(&mut runner);
    assert!(!toast(&runner).is_some_and(|toast| toast.starts_with("No clock")));
    runner
        .send(HostMessage::MidiRealtimeClock {
            pulses: 2,
            arrival: None,
        })
        .unwrap();
    assert_eq!(
        runner.transport.current_ppqn_pulse, 1,
        "external Sync follows the clock with no other switch"
    );
}

/// Play under external Sync with a MIDI In picked but not plugged in says so, as it does when no
/// MIDI In is picked, once the port list shows it missing.
#[test]
fn play_under_external_sync_warns_when_the_picked_midi_in_is_unplugged() {
    let toast = |runner: &NativeRunner| runner.display.toast.as_ref().map(|t| t.message.clone());
    for plugged in [false, true] {
        let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
        runner.test_set_midi_enabled(true);
        runner.midi.input_id = Some("keys".into());
        runner.transport.sync_source = SyncSource::External;
        let messages = device_input(&mut runner, json!({ "type": "button_s", "pressed": true }));
        assert!(
            messages.iter().any(|message| matches!(
                message,
                RunnerMessage::PlatformEffects { effects }
                    if effects.contains(&RuntimePlatformEffect::MidiListInputsRequest)
            )),
            "Play asks which MIDI In ports are there"
        );
        let mut inputs = vec![crate::MidiPort {
            id: "pads".into(),
            name: "Pads".into(),
        }];
        if plugged {
            inputs.push(crate::MidiPort {
                id: "keys".into(),
                name: "Keys".into(),
            });
        }
        runner
            .send(HostMessage::RuntimeResult {
                result: crate::RuntimeStoreResult::MidiListInputsResult { inputs },
            })
            .unwrap();
        let shown = toast(&runner);
        if plugged {
            assert!(!shown.is_some_and(|toast| toast.starts_with("No clock")));
        } else {
            assert_eq!(shown.as_deref(), Some("No clock: MIDI In unplugged"));
        }
    }
}

/// A hub that re-enumerates lists the picked MIDI In under a new ALSA address before the board's
/// reconnect reports it: Play still waits for its clock without calling it unplugged, and the
/// list marks it.
#[test]
fn a_picked_midi_in_listed_under_a_new_alsa_address_is_not_unplugged() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.test_set_midi_enabled(true);
    runner.midi.input_id = Some("name:Keys:Keys MIDI 1 20:0".into());
    runner.transport.sync_source = SyncSource::External;
    device_input(&mut runner, json!({ "type": "button_s", "pressed": true }));
    let inputs = vec![crate::MidiPort {
        id: "name:Keys:Keys MIDI 1 24:0".into(),
        name: "Keys:Keys MIDI 1 24:0".into(),
    }];
    runner
        .send(HostMessage::RuntimeResult {
            result: crate::RuntimeStoreResult::MidiListInputsResult { inputs },
        })
        .unwrap();
    let toast = runner.display.toast.as_ref().map(|t| t.message.clone());
    assert!(!toast.is_some_and(|toast| toast.starts_with("No clock")));
    let rows = super::super::midi_results::midi_port_rows(
        &runner.midi_inputs,
        runner.midi.input_id.as_deref(),
    );
    assert!(rows[0].2, "the list marks the port under its new address");
}
