//! What a reconnect tells the runtime: one status per MIDI Host port it reconnected, and one per
//! USB MIDI gadget direction after USB MIDI is switched on.

use super::connections::{MidiConnectEvent, MidiConnections};
use super::test_backend::TestMidiBackend;
use playback_runtime::{MidiPortDirection, RuntimeStoreResult};
use std::sync::Arc;
use std::time::{Duration, Instant};

fn statuses(
    received: &crate::runtime_handoff::Receiver<MidiConnectEvent>,
) -> Vec<(bool, Option<MidiPortDirection>, Option<String>)> {
    received
        .try_iter()
        .filter_map(|event| match event {
            MidiConnectEvent::Result(RuntimeStoreResult::MidiStatus {
                ok, port, message, ..
            }) => Some((ok, port, message)),
            _ => None,
        })
        .collect()
}

fn gadget_backend(names: (Vec<String>, Vec<String>)) -> TestMidiBackend {
    TestMidiBackend {
        output_names: names.0,
        input_names: names.1,
        selection_results: [Ok(()), Ok(())].into_iter().collect(),
        input_list_error: None,
    }
}

/// A USB MIDI gadget that never appears after USB MIDI is switched on reports each direction
/// failed once, when its appear checks run out, and a later toggle whose gadget connects reports
/// each direction connected once.
#[test]
fn a_usb_midi_toggle_reports_each_gadget_direction_once() {
    let (events, received) = crate::runtime_handoff::channel();
    let mut host = MidiConnections::new(events, Arc::new(|_| {}), false);
    host.set_test_backend(gadget_backend((Vec::new(), Vec::new())));
    host.set_usb_midi_out_enabled(true);
    let start = Instant::now();
    let checks = u64::from(super::connections::GADGET_APPEAR_CHECKS);
    for second in 1..=checks {
        assert!(statuses(&received).is_empty(), "second {second}");
        host.reconnect_if_ports_changed(start + Duration::from_secs(second));
    }
    let failed = statuses(&received);
    for second in checks + 1..checks + 4 {
        host.reconnect_if_ports_changed(start + Duration::from_secs(second));
    }
    assert!(statuses(&received).is_empty(), "one status per direction");
    assert_eq!(
        failed
            .iter()
            .map(|(ok, port, _)| (*ok, *port))
            .collect::<Vec<_>>(),
        vec![
            (false, Some(MidiPortDirection::Out)),
            (false, Some(MidiPortDirection::In))
        ]
    );
    assert!(failed.iter().all(|(_, _, message)| message
        .as_deref()
        .is_some_and(|text| text.contains("not found"))));

    host.set_usb_midi_out_enabled(false);
    let _ = statuses(&received);
    host.set_test_backend(gadget_backend(
        super::startup_tests::test_gadget_port_names(),
    ));
    host.set_usb_midi_out_enabled(true);
    host.reconnect_if_ports_changed(start + Duration::from_secs(60));
    assert_eq!(
        statuses(&received)
            .into_iter()
            .map(|(ok, port, _)| (ok, port))
            .collect::<Vec<_>>(),
        vec![
            (true, Some(MidiPortDirection::Out)),
            (true, Some(MidiPortDirection::In))
        ]
    );
}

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
