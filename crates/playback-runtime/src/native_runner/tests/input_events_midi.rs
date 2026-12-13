use super::*;
use crate::tests::support::FakeHost;
use crate::{HostMessage, PlaybackRuntime, RuntimeConfig, RuntimePlatformEffect};

fn midi_hold_runner() -> NativeRunner {
    let mut runner = NativeRunner::new(NativeRunnerConfig {
        behavior_id: "keys".into(),
        ..NativeRunnerConfig::default()
    })
    .unwrap();
    runner.instruments[0].kind = InstrumentType::Midi;
    runner.instruments[0].note_behavior = NoteBehavior::Hold;
    runner.instruments[0].midi_enabled = true;
    runner.test_set_midi_enabled(true);
    runner.midi.output_id = Some("out-1".into());
    runner.transport.transport = RuntimeTransportState::Playing;
    runner.rebuild_menu();
    runner.refresh_active_mapping_config();
    runner.sync_engine_runtime_config();
    runner
}

#[test]
pub(crate) fn usb_device_midi_routes_notes_and_internal_clock_without_host_selection() {
    let mut runner = midi_hold_runner();
    runner.midi.output_id = None;
    runner.audio_io.usb_midi_out_enabled = true;
    runner.midi.clock_out_enabled = true;
    runner.sync_engine_runtime_config();
    let mut runtime = PlaybackRuntime::new(RuntimeConfig::default());
    let mut host = FakeHost::default();

    runtime
        .dispatch_host_message(
            HostMessage::DeviceInput {
                input: json!({ "type": "other" }),
                request_snapshot: None,
            },
            &mut runner,
            &mut host,
        )
        .unwrap();
    assert!(runtime.config().midi_out_enabled);
    assert!(runner.midi.output_id.is_none());

    runtime
        .dispatch_host_message(
            HostMessage::DeviceInput {
                input: json!({ "type": "grid_press", "x": 2, "y": 3 }),
                request_snapshot: None,
            },
            &mut runner,
            &mut host,
        )
        .unwrap();
    assert!(host
        .midi_messages
        .iter()
        .any(|message| message.first().is_some_and(|status| status & 0xF0 == 0x90)));

    host.midi_messages.clear();
    runtime.advance(500, &mut runner, &mut host).unwrap();
    assert!(host.midi_messages.iter().any(|message| message == &[0xF8]));

    runner.test_set_midi_enabled(false);
    runtime
        .dispatch_host_message(
            HostMessage::DeviceInput {
                input: json!({ "type": "other" }),
                request_snapshot: None,
            },
            &mut runner,
            &mut host,
        )
        .unwrap();
    assert!(!runtime.config().midi_out_enabled);
    host.midi_messages.clear();
    runtime
        .dispatch_host_message(
            HostMessage::DeviceInput {
                input: json!({ "type": "grid_press", "x": 2, "y": 3 }),
                request_snapshot: None,
            },
            &mut runner,
            &mut host,
        )
        .unwrap();
    assert!(host.midi_messages.is_empty());
}

#[test]
pub(crate) fn disabling_global_midi_drains_held_midi_notes_before_gate_changes() {
    let mut runner = midi_hold_runner();

    let pressed = device_input(&mut runner, json!({ "type": "grid_press", "x": 2, "y": 3 }));
    assert!(pressed.iter().any(|message| matches!(
        message,
        RunnerMessage::MidiEvents { events }
            if events.iter().any(|event| matches!(event, MusicalEvent::NoteOn { duration_ms: None, .. }))
    )));

    assert!(runner.menu.focus_item_key("midiEnabled"));
    device_input(
        &mut runner,
        json!({ "type": "encoder_press", "id": "main" }),
    );
    let disabled = device_input(
        &mut runner,
        json!({ "type": "encoder_turn", "delta": -1, "id": "main" }),
    );
    device_input(
        &mut runner,
        json!({ "type": "encoder_press", "id": "main" }),
    );

    assert!(
        disabled.iter().any(|message| matches!(
            message,
            RunnerMessage::MidiEvents { events }
                if events.iter().any(|event| matches!(event, MusicalEvent::NoteOff { .. }))
        )),
        "{disabled:#?}"
    );
    assert!(disabled.iter().any(|message| matches!(
        message,
        RunnerMessage::RuntimeConfigChanged { config } if !config.midi_out_enabled
    )));
    assert!(!runner.midi.enabled);
}

#[test]
pub(crate) fn midi_enabled_user_edit_marks_system_dirty() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.auto_save_default = true;
    runner.config_dirty = false;
    let marks_before = runner.fast_autosave_marks;
    assert!(!runner.midi.enabled);
    assert!(runner.menu.focus_item_key("midiEnabled"));
    device_input(
        &mut runner,
        json!({ "type": "encoder_press", "id": "main" }),
    );
    device_input(
        &mut runner,
        json!({ "type": "encoder_turn", "delta": 1, "id": "main" }),
    );

    assert!(runner.midi.enabled);
    assert!(runner.pending.system_persistence.dirty_revision.is_some());
    assert_eq!(runner.fast_autosave_marks, marks_before);
    assert!(runner.pending.pending_autosave_payload_due_at.is_none());
}

/// Pause keeps a finger's MIDI note down without resetting the transport's phase; its finger-up
/// ends it once.
#[test]
pub(crate) fn pausing_keeps_a_held_fingers_midi_note_without_resetting_transport_phase() {
    let mut runner = midi_hold_runner();
    runner.transport.layer_ticks[runner.active_layer_index] = 7;
    runner.transport.current_ppqn_pulse = 13;
    let _ = device_input(&mut runner, json!({ "type": "grid_press", "x": 2, "y": 3 }));

    let paused = device_input(&mut runner, json!({ "type": "button_s", "pressed": true }));
    let note_off_count = paused
        .iter()
        .filter_map(|message| match message {
            RunnerMessage::MidiEvents { events } => Some(events),
            _ => None,
        })
        .flatten()
        .filter(|event| matches!(event, MusicalEvent::NoteOff { .. }))
        .count();

    assert_eq!(runner.transport.transport, RuntimeTransportState::Paused);
    assert_eq!(runner.transport.layer_ticks[runner.active_layer_index], 7);
    assert_eq!(runner.transport.current_ppqn_pulse, 13);
    assert_eq!(note_off_count, 0);
    let released = device_input(
        &mut runner,
        json!({ "type": "grid_release", "x": 2, "y": 3 }),
    );
    let note_offs = released
        .iter()
        .filter_map(|message| match message {
            RunnerMessage::MidiEvents { events } => Some(events),
            _ => None,
        })
        .flatten()
        .filter(|event| matches!(event, MusicalEvent::NoteOff { .. }))
        .count();
    assert_eq!(note_offs, 1);
}

/// The same through the runtime: Pause sends no note-off for the finger's note, its finger-up
/// one.
#[test]
pub(crate) fn a_held_fingers_midi_note_ends_once_at_its_finger_up_after_pause() {
    let mut runtime = PlaybackRuntime::new(RuntimeConfig {
        midi_out_enabled: true,
        ..RuntimeConfig::default()
    });
    let mut runner = midi_hold_runner();
    runner.transport.layer_ticks[runner.active_layer_index] = 7;
    runner.transport.current_ppqn_pulse = 13;
    let mut host = FakeHost::default();
    runtime
        .dispatch_host_message(
            HostMessage::DeviceInput {
                input: json!({ "type": "grid_press", "x": 2, "y": 3 }),
                request_snapshot: None,
            },
            &mut runner,
            &mut host,
        )
        .unwrap();
    host.midi_messages.clear();

    runtime
        .dispatch_host_message(
            HostMessage::DeviceInput {
                input: json!({ "type": "button_s", "pressed": true }),
                request_snapshot: None,
            },
            &mut runner,
            &mut host,
        )
        .unwrap();

    assert_eq!(runner.transport.transport, RuntimeTransportState::Paused);
    assert_eq!(runner.transport.layer_ticks[runner.active_layer_index], 7);
    assert_eq!(runner.transport.current_ppqn_pulse, 13);
    let note_offs = |host: &FakeHost| {
        host.midi_messages
            .iter()
            .filter(|message| message.first().is_some_and(|status| status & 0xF0 == 0x80))
            .count()
    };
    assert_eq!(note_offs(&host), 0);
    runtime
        .dispatch_host_message(
            HostMessage::DeviceInput {
                input: json!({ "type": "grid_release", "x": 2, "y": 3 }),
                request_snapshot: None,
            },
            &mut runner,
            &mut host,
        )
        .unwrap();
    assert_eq!(note_offs(&host), 1);
    assert!(host
        .effects
        .iter()
        .all(|effect| !matches!(effect, RuntimePlatformEffect::MidiPanic)));
}

/// A finger's One-Shot MIDI note through Pause: played directly it keeps sounding under the finger
/// and rings out its Gate, its note-off leaving when it ends; as an Arp turn Pause sends it its
/// note-off, which ends it only when Note Off is `cut`.
#[test]
fn pause_keeps_a_fingers_one_shot_midi_note_and_cuts_an_arp_turn_only_when_note_off_cuts() {
    for (cuts, arp) in [(true, false), (false, false), (true, true), (false, true)] {
        let mut runtime = PlaybackRuntime::new(RuntimeConfig {
            midi_out_enabled: true,
            ..RuntimeConfig::default()
        });
        let mut runner = midi_hold_runner();
        runner.instruments[0].note_behavior = NoteBehavior::Oneshot;
        runner.instruments[0].note_off_cuts = cuts;
        runner.instruments[0].gate.ms = 500;
        if arp {
            runner.layers[0].link.arp.mode = ArpMode::Up;
        }
        runner.sync_engine_runtime_config();
        let mut host = FakeHost::default();
        for input in [
            json!({ "type": "grid_press", "x": 2, "y": 3 }),
            json!({ "type": "button_s", "pressed": true }),
        ] {
            let request_snapshot = None;
            let message = HostMessage::DeviceInput {
                input,
                request_snapshot,
            };
            runtime
                .dispatch_host_message(message, &mut runner, &mut host)
                .unwrap();
        }
        assert_eq!(runner.transport.transport, RuntimeTransportState::Paused);
        let note_offs = |host: &FakeHost| {
            host.midi_messages
                .iter()
                .filter(|message| message.first().is_some_and(|status| status & 0xF0 == 0x80))
                .count()
        };
        let note_ons = host
            .midi_messages
            .iter()
            .filter(|message| message.first().is_some_and(|status| status & 0xF0 == 0x90))
            .count();
        assert_eq!(
            note_ons, 1,
            "cuts {cuts}, arp {arp}: {:?}",
            host.midi_messages
        );
        assert_eq!(
            note_offs(&host),
            usize::from(cuts && arp),
            "cuts {cuts}, arp {arp}"
        );
        if !arp {
            runtime
                .advance_duration(Duration::from_millis(600), &mut runner, &mut host)
                .unwrap();
            assert_eq!(note_offs(&host), 1, "cuts {cuts}");
        }
    }
}

/// A MIDI Inst. slot sends every Link note at its MIDI Velocity, as set from its menu row, whatever
/// velocity the layer's X Velocity lane gives the tile.
#[test]
fn a_midi_slot_sends_link_notes_at_its_midi_velocity() {
    let mut runner = midi_hold_runner();
    runner.layers[0].link.x.velocity.enabled = true;
    runner.refresh_active_mapping_config();
    let key = "instruments.0.midi.velocity";
    runner.menu.set_number_value_for_key(key, 37);
    runner.apply_or_schedule_menu_key(key).unwrap();
    let mut runtime = PlaybackRuntime::new(RuntimeConfig::default());
    let mut host = FakeHost::default();
    for input in [
        json!({ "type": "other" }),
        json!({ "type": "grid_press", "x": 6, "y": 3 }),
    ] {
        let message = HostMessage::DeviceInput {
            input,
            request_snapshot: None,
        };
        runtime
            .dispatch_host_message(message, &mut runner, &mut host)
            .unwrap();
    }
    let note_on = host
        .midi_messages
        .iter()
        .find(|message| message.first().is_some_and(|status| status & 0xF0 == 0x90));
    assert_eq!(note_on.and_then(|message| message.get(2)), Some(&37));
}
