use super::connections::MidiConnections;
use super::test_backend::TestMidiBackend;
use std::sync::{Arc, Mutex};
use std::time::Instant;

fn backend(input_names: &[&str], results: usize) -> TestMidiBackend {
    TestMidiBackend {
        output_names: Vec::new(),
        input_names: input_names.iter().map(|name| (*name).to_string()).collect(),
        selection_results: std::iter::repeat_with(|| Ok(())).take(results).collect(),
    }
}

/// A MIDI Host worker reading Notes In from the plugged-in Keyboard, and every message it fed
/// the runtime.
fn keyboard_input() -> (MidiConnections, Arc<Mutex<Vec<Vec<u8>>>>) {
    let received = Arc::new(Mutex::new(Vec::new()));
    let sink = received.clone();
    let (events, _) = crate::runtime_handoff::channel();
    let mut host = MidiConnections::new(
        events,
        Arc::new(move |bytes| sink.lock().unwrap().push(bytes)),
        false,
    );
    host.set_test_backend(backend(&["Keyboard"], 1));
    assert_eq!(host.select_input(Some("name:Keyboard".into())), Ok(()));
    assert!(host.midi_input_connected);
    (host, received)
}

fn all_notes_off() -> Vec<Vec<u8>> {
    (0..16)
        .map(|channel| vec![0xB0 | channel, 123, 0])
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

    assert!(!host.midi_input_connected);
    assert_eq!(*received.lock().unwrap(), all_notes_off());
}

#[test]
fn another_device_coming_or_going_leaves_the_keyboard_keys_down() {
    let (mut host, received) = keyboard_input();

    devices_changed(&mut host, &["Keyboard", "Pads"], 0);

    assert!(host.midi_input_connected);
    assert!(received.lock().unwrap().is_empty());
}

#[test]
fn selecting_another_input_lets_the_keyboard_keys_up() {
    let (mut host, received) = keyboard_input();
    host.set_test_backend(backend(&["Keyboard", "Pads"], 1));

    assert_eq!(host.select_input(Some("name:Pads".into())), Ok(()));

    assert!(host.midi_input_connected);
    assert_eq!(*received.lock().unwrap(), all_notes_off());
}

#[test]
fn switching_usb_midi_to_the_gadget_lets_the_keyboard_keys_up() {
    let (mut host, received) = keyboard_input();
    host.set_test_backend(TestMidiBackend {
        output_names: vec!["Octessera MIDI:Octessera MIDI 20:0".into()],
        input_names: vec!["Octessera MIDI".into()],
        selection_results: [Ok(()), Ok(())].into_iter().collect(),
    });

    host.set_usb_midi_out_enabled(true);

    assert!(host.midi_input_connected);
    assert_eq!(*received.lock().unwrap(), all_notes_off());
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

    assert!(host.midi_input_connected);
    assert!(received.lock().unwrap().is_empty());
}

/// A key held on a Hold synth when its keyboard is unplugged ends through Notes In's own key-up.
#[test]
fn a_key_held_on_an_unplugged_keyboard_is_let_up_in_the_runtime() {
    use playback_runtime::{
        MusicalEvent, NativeRunner, NativeRunnerConfig, PlaybackRuntime, RuntimeConfig,
    };
    let (handler, midi_rx) = crate::input::midi_input_channel();
    let (events, _) = crate::runtime_handoff::channel();
    let mut host = MidiConnections::new(events, handler.clone(), false);
    host.set_test_backend(backend(&["Keyboard"], 1));
    assert_eq!(host.select_input(Some("name:Keyboard".into())), Ok(()));
    let mut playback = PlaybackRuntime::new(RuntimeConfig::default());
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    let mut payload = runner.test_config_payload();
    payload["runtimeConfig"]["instruments"][0]["noteBehavior"] = "hold".into();
    runner.apply_config_payload(payload).unwrap();
    runner.test_set_midi_enabled(true);
    let mut adapter = super::drain_tests::TestHost::default();
    handler(vec![0x90, 60, 100]);
    super::drain_midi_messages(&midi_rx, &mut playback, &mut runner, &mut adapter);
    assert!(matches!(
        adapter.events.as_slice(),
        [MusicalEvent::NoteOn {
            channel: 0,
            note: 60,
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
            note: 60
        }]
    );
}
