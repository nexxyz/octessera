//! What a MIDI Host port reconnect tells the runtime: one status per port it reconnected.

use super::connections::{MidiConnectEvent, MidiConnections};
use super::test_backend::TestMidiBackend;
use playback_runtime::{MidiPortDirection, RuntimeStoreResult};
use std::sync::Arc;
use std::time::Instant;

/// A remembered MIDI In that fails to reconnect when its device comes back reports a failed
/// status for MIDI In alone.
#[test]
fn a_failed_input_reconnect_reports_for_midi_in() {
    let (events, received) = crate::runtime_handoff::channel();
    let mut host = MidiConnections::new(events, Arc::new(|_| {}), false);
    host.set_test_backend(TestMidiBackend {
        output_names: Vec::new(),
        input_names: Vec::new(),
        selection_results: Default::default(),
        input_list_error: None,
    });
    assert_eq!(host.select_input(Some("name:Keyboard".into())), Ok(()));
    let _ = received.try_iter().count();

    host.set_test_backend(TestMidiBackend {
        output_names: Vec::new(),
        input_names: vec!["Keyboard".into()],
        selection_results: [Err("port busy".to_string())].into_iter().collect(),
        input_list_error: None,
    });
    host.port_watch.assume_known(vec![("midiC9D0".into(), 1)]);
    host.reconnect_if_ports_changed(Instant::now());

    let statuses = received
        .try_iter()
        .filter_map(|event| match event {
            MidiConnectEvent::Result(RuntimeStoreResult::MidiStatus { ok, port, .. }) => {
                Some((ok, port))
            }
            _ => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(statuses, vec![(false, Some(MidiPortDirection::In))]);
}
