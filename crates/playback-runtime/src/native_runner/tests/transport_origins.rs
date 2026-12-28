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
    runner.refresh_all_layer_links();
    runner.transport.transport = RuntimeTransportState::Paused;
    runner.display.ui.fn_held = true;

    device_input(
        &mut runner,
        json!({ "type": "encoder_turn", "delta": 1, "id": "main" }),
    );
    assert_eq!(
        runner.transport.layer_clocks[runner.active_layer_index]
            .behavior
            .ticks,
        1
    );
    assert_eq!(runner.transport.transport, RuntimeTransportState::Paused);

    runner.display.ui.fn_held = false;
    device_input(&mut runner, json!({ "type": "button_s", "pressed": true }));
    assert_eq!(runner.transport.transport, RuntimeTransportState::Playing);
    assert_eq!(
        runner.transport.layer_clocks[runner.active_layer_index]
            .behavior
            .ticks,
        1
    );

    runner.send(HostMessage::MidiRealtimeStop).unwrap();
    assert_eq!(
        runner.transport.layer_clocks[runner.active_layer_index]
            .behavior
            .ticks,
        0
    );
    device_input(&mut runner, json!({ "type": "button_s", "pressed": true }));
    assert_eq!(runner.transport.transport, RuntimeTransportState::Playing);
    assert_eq!(
        runner.transport.layer_clocks[runner.active_layer_index]
            .behavior
            .ticks,
        1,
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

/// The host's status for the picked MIDI In `id`: connected, or remembered but not connected.
fn midi_in_status(runner: &mut NativeRunner, id: &str, connected: bool) {
    let unplugged = (!connected).then_some(MidiInStatus::Unplugged);
    send_midi_in_status(runner, id, unplugged.unwrap_or(MidiInStatus::Connected));
}

#[derive(Clone, Copy, Debug)]
enum MidiInStatus {
    Unreported,
    Connected,
    Unplugged,
    Failed,
}

/// The host's `status` for the picked MIDI In `id`, as both hosts word it; none when unreported.
fn send_midi_in_status(runner: &mut NativeRunner, id: &str, status: MidiInStatus) {
    if matches!(status, MidiInStatus::Unreported) {
        return;
    }
    let error = matches!(status, MidiInStatus::Failed).then(|| "port in use".to_string());
    let unplugged = matches!(status, MidiInStatus::Unplugged);
    let result = crate::midi_port_status(
        crate::MidiPortDirection::In,
        error,
        unplugged,
        (None, Some(id.into())),
        false,
    );
    runner.send(HostMessage::RuntimeResult { result }).unwrap();
}

fn midi_inputs_listed(runner: &mut NativeRunner, ids: &[&str]) {
    let inputs = ids
        .iter()
        .map(|id| crate::MidiPort {
            id: (*id).into(),
            name: id.trim_start_matches("name:").into(),
        })
        .collect();
    runner
        .send(HostMessage::RuntimeResult {
            result: crate::RuntimeStoreResult::MidiListInputsResult { inputs },
        })
        .unwrap();
}

/// Play under external Sync with a MIDI In picked but not connected says why, as it does when no
/// MIDI In is picked, once the port list comes: unplugged or failed (listed, but the host could
/// not open it), as the host's last status says. Before the host's first status it says nothing.
#[test]
fn play_under_external_sync_warns_when_the_picked_midi_in_is_unplugged_or_failed() {
    let toast = |runner: &NativeRunner| runner.display.toast.as_ref().map(|t| t.message.clone());
    for (status, listed, warning) in [
        (MidiInStatus::Unreported, &["pads"][..], None),
        (MidiInStatus::Connected, &["pads", "keys"], None),
        (
            MidiInStatus::Unplugged,
            &["pads"],
            Some("No clock: MIDI In unplugged"),
        ),
        (
            MidiInStatus::Failed,
            &["pads", "keys"],
            Some("No clock: MIDI In failed"),
        ),
    ] {
        let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
        runner.test_set_midi_enabled(true);
        runner.midi.input_id = Some("keys".into());
        runner.transport.sync_source = SyncSource::External;
        send_midi_in_status(&mut runner, "keys", status);
        let messages = device_input(&mut runner, json!({ "type": "button_s", "pressed": true }));
        assert!(
            messages.iter().any(|message| matches!(
                message,
                RunnerMessage::PlatformEffects { effects }
                    if effects.contains(&RuntimePlatformEffect::MidiListInputsRequest)
            )),
            "Play asks which MIDI In ports are there"
        );
        runner.display.toast = None;
        midi_inputs_listed(&mut runner, listed);
        assert_eq!(toast(&runner).as_deref(), warning, "{status:?}");
        assert_eq!(runner.transport.transport, RuntimeTransportState::Playing);
    }
}

/// Play's clock check and the MIDI In list follow what the host reports, not the port names: a
/// port the host connected under a new ALSA address is marked and not unplugged, while an
/// identical twin listed where the unplugged pick was is neither, since the host left it alone.
#[test]
fn the_midi_in_mark_and_clock_check_follow_the_hosts_status() {
    const PICKED: &str = "name:Keys:Keys MIDI 1 20:0";
    const OTHER: &str = "name:Keys:Keys MIDI 1 24:0";
    for (reported, connected, marked) in [(OTHER, true, true), (PICKED, false, false)] {
        let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
        runner.test_set_midi_enabled(true);
        runner.midi.input_id = Some(PICKED.into());
        runner.transport.sync_source = SyncSource::External;
        midi_in_status(&mut runner, reported, connected);
        device_input(&mut runner, json!({ "type": "button_s", "pressed": true }));
        runner.display.toast = None;
        midi_inputs_listed(&mut runner, &[OTHER]);
        let toast = runner.display.toast.as_ref().map(|t| t.message.clone());
        assert_eq!(
            toast.as_deref() == Some("No clock: MIDI In unplugged"),
            !connected,
            "{reported}"
        );
        let rows = super::super::midi_results::midi_port_rows(
            &runner.midi_inputs,
            runner.midi.input_id.as_deref(),
        );
        assert_eq!(rows[0].2, marked, "{reported}");
    }
}

/// A MIDI Continue from Stopped starts like Play, whatever was changed or stepped by hand before.
#[test]
fn midi_continue_from_stopped_starts_like_play() {
    for external in [false, true] {
        let view = |start: HostMessage| {
            let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
            runner.select_layer_behavior(0, "sequencer").unwrap();
            runner.midi.respond_to_start_stop = true;
            runner.test_set_midi_enabled(true);
            runner.skip_startup_splash();
            if external {
                runner.transport.sync_source = SyncSource::External;
            }
            for (key, value) in [
                ("transport.swingA", 1),
                ("transport.swingB", 7),
                ("layers.0.build.sequencer.pagesX", 3),
                ("layers.0.build.sequencer.advanceSteps", 4),
                ("layers.0.build.sequencer.pageX", 2),
            ] {
                super::tempo_modulation::set_menu_number(&mut runner, key, value);
            }
            held(&mut runner, "button_fn", |runner| {
                turn_main(runner, 1);
            });
            runner.send(start).unwrap();
            let clock = if external {
                HostMessage::MidiRealtimeClock {
                    pulses: 2,
                    arrival: None,
                }
            } else {
                HostMessage::TransportPulseStep {
                    pulses: 1,
                    source: SyncSource::Internal,
                    at_ppqn_pulse: None,
                    request_snapshot: Some(false),
                }
            };
            runner.send(clock).unwrap();
            let engine = &runner.layers[0].engine;
            (
                engine.shown_scan_line().next(),
                engine.state().pages().map(|pages| pages.playing),
                runner.transport.swung_ppqn_pulse,
            )
        };
        let continued = view(HostMessage::MidiRealtimeContinue);
        assert_eq!(continued, view(HostMessage::MidiRealtimeStart));
        assert_eq!(continued.1, Some((1, 1)));
    }
}
