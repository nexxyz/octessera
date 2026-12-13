use super::*;

const ALL_NOTES_OFF: u8 = 123;

fn midi_keys_runner() -> NativeRunner {
    midi_keys_runner_with(NativeRunnerConfig::default())
}

fn midi_keys_runner_with(config: NativeRunnerConfig) -> NativeRunner {
    let mut runner = NativeRunner::new(NativeRunnerConfig {
        behavior_id: "keys".into(),
        ..config
    })
    .unwrap();
    let mut instrument = NativeInstrumentSlot::new(0);
    instrument.kind = InstrumentType::Midi;
    instrument.midi_enabled = true;
    instrument.midi_channel = 3;
    runner.instruments[0] = instrument;
    runner.test_set_midi_enabled(true);
    runner.transport.transport = RuntimeTransportState::Playing;
    runner.sync_engine_runtime_config();
    runner
}

fn shift_stop(runner: &mut NativeRunner) -> Vec<RunnerMessage> {
    let mut messages = device_input(runner, json!({ "type": "button_shift", "pressed": true }));
    messages.extend(device_input(
        runner,
        json!({ "type": "button_s", "pressed": true }),
    ));
    messages.extend(device_input(
        runner,
        json!({ "type": "button_shift", "pressed": false }),
    ));
    messages
}

fn all_notes_off_channels(messages: &[RunnerMessage]) -> Vec<u8> {
    routed_events(messages, true)
        .iter()
        .filter_map(|event| match event {
            MusicalEvent::Cc {
                channel,
                controller: ALL_NOTES_OFF,
                value: 0,
            } => Some(*channel),
            _ => None,
        })
        .collect()
}

#[test]
pub(crate) fn stop_sends_all_notes_off_once_to_each_midi_channel_that_sounded() {
    let mut runner = midi_keys_runner();
    assert!(all_notes_off_channels(&shift_stop(&mut runner)).is_empty());

    runner.transport.transport = RuntimeTransportState::Playing;
    grid_tap(&mut runner, 2, 3);
    let stopped = shift_stop(&mut runner);
    assert_eq!(runner.transport.transport, RuntimeTransportState::Stopped);
    assert_eq!(all_notes_off_channels(&stopped), vec![2]);

    assert!(all_notes_off_channels(&shift_stop(&mut runner)).is_empty());
}

#[test]
pub(crate) fn host_and_external_stops_send_all_notes_off_too() {
    for external in [false, true] {
        let mut runner = midi_keys_runner();
        runner.midi.clock_in_enabled = true;
        grid_tap(&mut runner, 2, 3);
        let message = if external {
            HostMessage::MidiRealtimeStop
        } else {
            HostMessage::TransportStop
        };
        let stopped = runner.send(message).unwrap();
        assert_eq!(
            all_notes_off_channels(&stopped),
            vec![2],
            "external {external}"
        );
    }
}

/// Hardware Test cuts every sound as Stop does; a USB SD2 transfer start ends the MIDI notes at
/// once and leaves the internal audio to the host, which silences it once it takes the start.
#[test]
pub(crate) fn hardware_test_and_usb_sd2_transfer_end_sounded_midi_notes() {
    for (key, cuts_internal_audio) in [
        ("system.hardwareTest", true),
        ("usb.sdTransferStart", false),
    ] {
        let mut runner = midi_keys_runner_with(NativeRunnerConfig {
            jack_audio_required: true,
            ..NativeRunnerConfig::default()
        });
        grid_tap(&mut runner, 2, 3);
        assert!(runner.menu.focus_item_key(key), "{key}");
        let mut messages = device_input(
            &mut runner,
            json!({ "type": "encoder_press", "id": "main" }),
        );
        messages.extend(confirm_current_dialog(&mut runner));
        assert_eq!(runner.transport.transport, RuntimeTransportState::Stopped);
        assert_eq!(all_notes_off_channels(&messages), vec![2], "{key}");
        let silenced = messages
            .iter()
            .any(|message| matches!(message, RunnerMessage::SilenceInternalAudio));
        assert_eq!(silenced, cuts_internal_audio, "{key}");
    }
}
