use super::connections::MidiConnections;
use super::port_watch::NodeChange;
use super::test_backend::TestMidiBackend;
use playback_runtime::{
    MusicalEvent, NativeRunner, NativeRunnerConfig, PlaybackRuntime, RuntimeConfig,
};
use std::sync::{Arc, Mutex};
use std::time::Instant;

/// The ALSA name of a keyboard on sound card 2, whose sequencer client is 24.
const CARD_2_KEYBOARD: &str = "Keyboard:Keyboard MIDI 1 24:0";

fn backend(input_names: &[&str], results: usize) -> TestMidiBackend {
    TestMidiBackend {
        output_names: Vec::new(),
        input_names: input_names.iter().map(|name| (*name).to_string()).collect(),
        selection_results: std::iter::repeat_with(|| Ok(())).take(results).collect(),
        input_list_error: None,
    }
}

/// A `MidiHost` worker reading Notes In from the plugged-in Keyboard, and every message it fed
/// the runtime.
fn keyboard_input() -> (MidiConnections, Arc<Mutex<Vec<Vec<u8>>>>) {
    input_on("Keyboard")
}

fn input_on(port: &str) -> (MidiConnections, Arc<Mutex<Vec<Vec<u8>>>>) {
    let received = Arc::new(Mutex::new(Vec::new()));
    let sink = received.clone();
    let (events, _) = crate::runtime_handoff::channel();
    let mut host = MidiConnections::new(
        events,
        Arc::new(move |bytes| sink.lock().unwrap().push(bytes)),
        false,
    );
    host.set_test_backend(backend(&[port], 1));
    assert_eq!(host.select_input(Some(format!("name:{port}"))), Ok(()));
    assert!(host.midi_input_connected());
    (host, received)
}

fn input_let_go() -> Vec<Vec<u8>> {
    (0..16)
        .flat_map(|channel| [123, 121].map(|controller| vec![0xB0 | channel, controller, 0]))
        .collect()
}

fn devices_changed(host: &mut MidiConnections, input_names: &[&str], results: usize) {
    host.set_test_backend(backend(input_names, results));
    host.port_watch.assume_known(vec![("midiC9D0".into(), 1)]);
    host.reconnect_if_ports_changed(Instant::now());
}

#[test]
fn unplugging_the_notes_in_keyboard_sends_all_notes_off_on_every_channel() {
    let (mut host, received) = keyboard_input();

    devices_changed(&mut host, &[], 0);

    assert!(!host.midi_input_connected());
    assert_eq!(*received.lock().unwrap(), input_let_go());
}

#[test]
fn another_device_coming_or_going_leaves_the_keyboard_keys_down() {
    let (mut host, received) = keyboard_input();

    devices_changed(&mut host, &["Keyboard", "Pads"], 0);

    assert!(host.midi_input_connected());
    assert!(received.lock().unwrap().is_empty());
}

#[test]
fn a_keyboard_listed_under_a_new_client_number_is_reconnected() {
    let (mut host, received) = input_on("Keyboard:Keyboard MIDI 1 20:0");

    devices_changed(&mut host, &["Keyboard:Keyboard MIDI 1 24:0"], 1);

    assert!(host.midi_input_connected());
    assert_eq!(*received.lock().unwrap(), input_let_go());
}

#[test]
fn unplugging_one_of_two_identical_keyboards_lets_its_keys_up_and_leaves_the_other() {
    let (mut host, received) = input_on("Keyboard:Keyboard MIDI 1 20:0");
    host.set_test_backend(backend(
        &[
            "Keyboard:Keyboard MIDI 1 20:0",
            "Keyboard:Keyboard MIDI 1 24:0",
        ],
        1,
    ));
    assert_eq!(
        host.select_input(Some("name:Keyboard:Keyboard MIDI 1 20:0".into())),
        Ok(())
    );
    received.lock().unwrap().clear();

    devices_changed(&mut host, &["Keyboard:Keyboard MIDI 1 24:0"], 1);

    assert!(!host.midi_input_connected());
    assert_eq!(
        host.host_midi_input_id.as_deref(),
        Some("name:Keyboard:Keyboard MIDI 1 20:0")
    );
    assert_eq!(*received.lock().unwrap(), input_let_go());
}

#[test]
fn selecting_another_input_lets_the_keyboard_keys_up() {
    let (mut host, received) = keyboard_input();
    host.set_test_backend(backend(&["Keyboard", "Pads"], 1));

    assert_eq!(host.select_input(Some("name:Pads".into())), Ok(()));

    assert!(host.midi_input_connected());
    assert_eq!(*received.lock().unwrap(), input_let_go());
}

#[test]
fn switching_midi_to_the_computer_lets_the_keyboard_keys_up() {
    let (mut host, received) = keyboard_input();
    host.set_test_backend(TestMidiBackend {
        output_names: vec!["Octessera MIDI:Octessera MIDI 20:0".into()],
        input_names: vec!["Octessera MIDI".into()],
        selection_results: [Ok(()), Ok(())].into_iter().collect(),
        input_list_error: None,
    });

    host.set_midi_to_computer(true);

    assert!(host.midi_input_connected());
    assert_eq!(*received.lock().unwrap(), input_let_go());
}

#[test]
fn selecting_an_input_with_none_connected_sends_nothing() {
    let received = Arc::new(Mutex::new(Vec::new()));
    let sink = received.clone();
    let (events, _) = crate::runtime_handoff::channel();
    let mut host = MidiConnections::new(
        events,
        Arc::new(move |bytes| sink.lock().unwrap().push(bytes)),
        false,
    );
    host.set_test_backend(backend(&[], 0));
    assert_eq!(host.select_input(Some("name:Keyboard".into())), Ok(()));
    devices_changed(&mut host, &["Keyboard"], 1);

    assert!(host.midi_input_connected());
    assert!(received.lock().unwrap().is_empty());
}

/// A key held on a Hold synth when its keyboard is unplugged ends through its tile's own release.
#[test]
fn a_key_held_on_an_unplugged_keyboard_is_let_up_in_the_runtime() {
    let (handler, midi_rx) = crate::input::midi_input_channel();
    let (events, _) = crate::runtime_handoff::channel();
    let mut host = MidiConnections::new(events, handler.clone(), false);
    host.set_test_backend(backend(&["Keyboard"], 1));
    assert_eq!(host.select_input(Some("name:Keyboard".into())), Ok(()));
    let mut playback = PlaybackRuntime::new(RuntimeConfig::default());
    let mut runner = hold_runner();
    let mut adapter = super::drain_tests::TestHost::default();
    handler(vec![0x90, 62, 100]);
    super::drain_midi_messages(&midi_rx, &mut playback, &mut runner, &mut adapter);
    assert!(matches!(
        adapter.events.as_slice(),
        [MusicalEvent::NoteOn {
            channel: 0,
            note: 62,
            duration_ms: None,
            ..
        }]
    ));

    devices_changed(&mut host, &[], 0);
    super::drain_midi_messages(&midi_rx, &mut playback, &mut runner, &mut adapter);

    assert_eq!(
        adapter.events[1..],
        [MusicalEvent::NoteOff {
            channel: 0,
            note: 62
        }]
    );
}

/// A Keys layer on I1, which holds a key's note until its key-up; its default scale has the D4 of
/// note 62.
fn hold_runner() -> NativeRunner {
    let mut runner = NativeRunner::new(NativeRunnerConfig {
        behavior_id: "keys".into(),
        ..NativeRunnerConfig::default()
    })
    .unwrap();
    let mut payload = runner.test_config_payload();
    payload["runtimeConfig"]["instruments"][0]["noteBehavior"] = "hold".into();
    runner.apply_config_payload(payload).unwrap();
    runner.test_set_midi_enabled(true);
    runner
}

#[test]
fn another_device_replugged_under_its_node_leaves_the_keyboard_keys_down() {
    let (mut host, received) = input_on(CARD_2_KEYBOARD);
    host.set_test_backend(backend(&[CARD_2_KEYBOARD], 0));

    host.reconnect_for(NodeChange::Recreated(vec!["midiC1D0".into()]));

    assert!(host.midi_input_connected());
    assert!(received.lock().unwrap().is_empty());
}

#[test]
fn the_keyboard_replugged_under_its_node_reconnects_and_lets_its_keys_up() {
    let (mut host, received) = input_on(CARD_2_KEYBOARD);
    host.set_test_backend(backend(&[CARD_2_KEYBOARD], 1));

    host.reconnect_for(NodeChange::Recreated(vec!["midiC2D0".into()]));

    assert!(host.midi_input_connected());
    assert_eq!(*received.lock().unwrap(), input_let_go());
}

#[test]
fn a_gadget_input_is_reconnected_only_when_the_gadget_node_was_recreated() {
    let gadget_in = "Octessera MIDI:Octessera MIDI 20:0";
    let gadget_backend = |results| TestMidiBackend {
        output_names: vec![gadget_in.into()],
        input_names: vec![gadget_in.into()],
        selection_results: std::iter::repeat_with(|| Ok(())).take(results).collect(),
        input_list_error: None,
    };
    let received = Arc::new(Mutex::new(Vec::new()));
    let sink = received.clone();
    let (events, _) = crate::runtime_handoff::channel();
    let mut host = MidiConnections::new(
        events,
        Arc::new(move |bytes| sink.lock().unwrap().push(bytes)),
        false,
    );
    host.set_test_backend(gadget_backend(2));
    host.set_midi_to_computer(true);
    assert!(host.midi_input_connected());

    host.set_test_backend(gadget_backend(1));
    host.reconnect_for(NodeChange::Recreated(vec!["midiC3D0".into()]));
    assert!(host.midi_output_connected && host.midi_input_connected());
    assert!(received.lock().unwrap().is_empty());

    host.set_test_backend(gadget_backend(2));
    host.reconnect_for(NodeChange::Recreated(vec!["midiC1D0".into()]));
    assert!(host.midi_output_connected && host.midi_input_connected());
    assert_eq!(*received.lock().unwrap(), input_let_go());

    received.lock().unwrap().clear();
    host.set_test_backend(gadget_backend(0));
    host.reconnect_for(NodeChange::AddedOrRemoved);
    assert!(host.midi_output_connected && host.midi_input_connected());
    assert!(received.lock().unwrap().is_empty());
}

/// The lost keyboard's All Notes Off reaches the runtime before the next keyboard's first key,
/// even when both land in one drain, so that key stays down.
#[test]
fn a_key_struck_right_after_a_port_loss_stays_down() {
    let (handler, midi_rx) = crate::input::midi_input_channel();
    let mut playback = PlaybackRuntime::new(RuntimeConfig::default());
    let mut runner = hold_runner();
    let mut adapter = super::drain_tests::TestHost::default();
    for bytes in input_let_go() {
        handler(bytes);
    }
    handler(vec![0x90, 62, 100]);

    super::drain_midi_messages(&midi_rx, &mut playback, &mut runner, &mut adapter);

    assert!(matches!(
        adapter.events.as_slice(),
        [MusicalEvent::NoteOn {
            channel: 0,
            note: 62,
            duration_ms: None,
            ..
        }]
    ));
}
