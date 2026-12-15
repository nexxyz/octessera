use super::*;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

fn held_runner() -> (NativeRunner, Arc<AtomicBool>) {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.test_set_midi_enabled(true);
    runner.midi.respond_to_start_stop = true;
    runner.send(HostMessage::MidiRealtimeStop).unwrap();
    let hold = Arc::new(AtomicBool::new(true));
    runner.set_playback_hold(hold.clone());
    (runner, hold)
}

fn refused_with_toast(runner: &mut NativeRunner, messages: &[RunnerMessage]) {
    assert_ne!(
        runner.transport.transport,
        RuntimeTransportState::Playing,
        "the transport must not start"
    );
    assert_eq!(
        runner
            .display
            .toast
            .as_ref()
            .map(|toast| toast.message.as_str()),
        Some("Backup running...")
    );
    let _ = messages;
}

#[test]
fn the_play_button_does_not_start_the_transport_while_playback_is_held() {
    let (mut runner, hold) = held_runner();

    let messages = device_input(&mut runner, json!({"type":"button_s","pressed":true}));
    refused_with_toast(&mut runner, &messages);

    hold.store(false, Ordering::Release);
    device_input(&mut runner, json!({"type":"button_s","pressed":true}));
    assert_eq!(runner.transport.transport, RuntimeTransportState::Playing);
}

#[test]
fn midi_start_does_not_start_the_transport_while_playback_is_held() {
    let (mut runner, hold) = held_runner();

    let messages = runner.send(HostMessage::MidiRealtimeStart).unwrap();
    refused_with_toast(&mut runner, &messages);

    hold.store(false, Ordering::Release);
    runner.send(HostMessage::MidiRealtimeStart).unwrap();
    assert_eq!(runner.transport.transport, RuntimeTransportState::Playing);
}

#[test]
fn midi_continue_does_not_start_the_transport_while_playback_is_held() {
    let (mut runner, hold) = held_runner();

    let messages = runner.send(HostMessage::MidiRealtimeContinue).unwrap();
    refused_with_toast(&mut runner, &messages);

    hold.store(false, Ordering::Release);
    runner.send(HostMessage::MidiRealtimeContinue).unwrap();
    assert_eq!(runner.transport.transport, RuntimeTransportState::Playing);
}

#[test]
fn a_hold_set_while_the_transport_plays_leaves_it_playing_and_stop_still_works() {
    let (mut runner, hold) = held_runner();
    hold.store(false, Ordering::Release);
    device_input(&mut runner, json!({"type":"button_s","pressed":true}));
    hold.store(true, Ordering::Release);

    runner.send(HostMessage::TransportStop).unwrap();

    assert_eq!(runner.transport.transport, RuntimeTransportState::Stopped);
}

#[test]
fn the_hold_survives_a_full_config_apply_that_replaces_the_runner() {
    let (mut runner, _hold) = held_runner();
    runner
        .apply_config_payload(crate::pi_default_config())
        .unwrap();

    let messages = device_input(&mut runner, json!({"type":"button_s","pressed":true}));

    refused_with_toast(&mut runner, &messages);
}
