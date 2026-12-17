use super::connections::{MidiConnectEvent, MidiConnections, GADGET_APPEAR_CHECKS};
use super::test_backend::TestMidiBackend;
use super::*;
use playback_runtime::{
    HostMessage, MidiPort, RuntimePlatformEffect, RuntimePlatformRequest, RuntimeStoreResult,
};
use std::time::{Duration, Instant};

fn backend(
    output_names: impl IntoIterator<Item = String>,
    input_names: impl IntoIterator<Item = String>,
    results: impl IntoIterator<Item = Result<(), String>>,
) -> TestMidiBackend {
    TestMidiBackend {
        output_names: output_names.into_iter().collect(),
        input_names: input_names.into_iter().collect(),
        selection_results: results.into_iter().collect(),
        input_list_error: None,
    }
}

fn connections(
    usb_midi_out_enabled: bool,
    output_names: impl IntoIterator<Item = String>,
    input_names: impl IntoIterator<Item = String>,
    results: impl IntoIterator<Item = Result<(), String>>,
) -> MidiConnections {
    let (events, _) = crate::runtime_handoff::channel();
    let mut connections = MidiConnections::new(events, Arc::new(|_| {}), usb_midi_out_enabled);
    connections.set_test_backend(backend(output_names, input_names, results));
    connections
}

pub(super) fn test_gadget_port_names() -> (Vec<String>, Vec<String>) {
    (
        vec![
            "MIDI Through Port-0".into(),
            "Octessera MIDI:Octessera MIDI 20:0".into(),
        ],
        vec!["MIDI Through Port-0".into(), "Octessera MIDI".into()],
    )
}

fn request(effect: RuntimePlatformEffect) -> RuntimePlatformRequest {
    RuntimePlatformRequest::new(effect, "midi-request".into(), Some(7))
}

fn midi_status(result: Option<RuntimeStoreResult>) -> Option<(bool, Option<String>)> {
    match result {
        None => None,
        Some(RuntimeStoreResult::MidiStatus { ok, message, .. }) => Some((ok, message)),
        Some(result) => panic!("unexpected MIDI result: {result:?}"),
    }
}

#[test]
fn a_gadget_pick_answers_for_its_own_direction() {
    let (output_names, input_names) = test_gadget_port_names();
    let mut host = connections(true, output_names, input_names, [Ok(()), Ok(())]);
    assert_eq!(
        host.list_outputs().unwrap(),
        vec![MidiPort {
            id: "name:MIDI Through Port-0".into(),
            name: "MIDI Through Port-0".into(),
        }]
    );

    let output = host.handle_selection(&RuntimePlatformEffect::MidiSelectOutput { id: None });
    assert_eq!(midi_status(output), Some((true, None)));

    let input = host.handle_selection(&RuntimePlatformEffect::MidiSelectInput { id: None });
    assert_eq!(midi_status(input), Some((true, None)));
}

/// In USB MIDI gadget mode the gadget output's old error fails no MIDI In pick.
#[test]
fn an_old_gadget_output_error_does_not_fail_an_input_pick() {
    let (output_names, input_names) = test_gadget_port_names();
    let mut host = connections(
        true,
        output_names,
        input_names,
        [Err("output failed".into()), Ok(())],
    );

    let output = host.handle_selection(&RuntimePlatformEffect::MidiSelectOutput { id: None });
    assert_eq!(
        midi_status(output),
        Some((false, Some("output failed".into())))
    );

    let input = host.handle_selection(&RuntimePlatformEffect::MidiSelectInput { id: None });
    assert_eq!(midi_status(input), Some((true, None)));
}

#[test]
fn a_remembered_host_port_connects_when_it_is_plugged_in() {
    let mut host = connections(false, Vec::new(), Vec::new(), []);
    assert_eq!(host.select_output(Some("name:Keyboard".into())), Ok(()));
    assert!(!host.midi_output_connected);

    host.set_test_backend(backend(["Keyboard".to_string()], [], [Ok(())]));
    host.port_watch.assume_known(vec![("midiC9D0".into(), 1)]);
    host.reconnect_if_ports_changed(Instant::now());

    assert!(host.midi_output_connected);
    assert_eq!(host.host_midi_output_id.as_deref(), Some("name:Keyboard"));
}

#[test]
fn another_device_coming_or_going_keeps_connected_host_ports() {
    let (events, sent) = crate::runtime_handoff::channel();
    let mut host = MidiConnections::new(events, Arc::new(|_| {}), false);
    host.set_test_backend(backend(["Keyboard".to_string()], [], [Ok(())]));
    assert_eq!(host.select_output(Some("name:Keyboard".into())), Ok(()));
    let _ = sent.try_iter().count();

    host.set_test_backend(backend(
        ["Keyboard".to_string(), "Pads".to_string()],
        [],
        [],
    ));
    host.port_watch.assume_known(vec![("midiC9D0".into(), 1)]);
    host.reconnect_if_ports_changed(Instant::now());

    assert!(host.midi_output_connected);
    assert_eq!(sent.try_iter().count(), 0);

    host.set_test_backend(backend(["Pads".to_string()], [], []));
    host.port_watch.assume_known(vec![("midiC9D0".into(), 1)]);
    host.reconnect_if_ports_changed(Instant::now());

    assert!(!host.midi_output_connected);
}

#[test]
fn a_missing_remembered_host_port_reports_not_connected_until_it_is_plugged_in() {
    let (events, received) = crate::runtime_handoff::channel();
    let mut host = MidiConnections::new(events, Arc::new(|_| {}), false);
    host.set_test_backend(backend(Vec::new(), Vec::new(), []));

    let output = host.handle_selection(&RuntimePlatformEffect::MidiSelectOutput {
        id: Some("name:Keyboard".into()),
    });
    assert_eq!(
        midi_status(output),
        Some((true, Some("not connected".into())))
    );

    host.set_test_backend(backend(["Keyboard".to_string()], [], [Ok(())]));
    host.port_watch.assume_known(vec![("midiC9D0".into(), 1)]);
    host.reconnect_if_ports_changed(Instant::now());

    let statuses = received
        .try_iter()
        .filter_map(|event| match event {
            MidiConnectEvent::Result(result) => midi_status(Some(result)),
            MidiConnectEvent::Output(_) => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(statuses.last(), Some(&(true, None)));
}

#[test]
fn the_gadget_port_reconnects_after_a_gadget_rebuild() {
    let mut host = connections(true, Vec::new(), Vec::new(), []);
    assert!(host.select_output(None).is_err());
    assert!(host.select_input(None).is_err());

    let (output_names, input_names) = test_gadget_port_names();
    host.set_test_backend(backend(output_names, input_names, [Ok(()), Ok(())]));
    host.port_watch.assume_known(vec![("midiC9D0".into(), 1)]);
    host.reconnect_if_ports_changed(Instant::now());

    assert!(host.midi_output_connected);
    assert!(host.midi_input_connected());
    assert!(host.midi_output_connected && host.midi_input_connected());
}

#[test]
fn the_gadget_port_reconnects_when_it_returns_after_a_teardown() {
    let (output_names, input_names) = test_gadget_port_names();
    let mut host = connections(
        true,
        output_names.clone(),
        input_names.clone(),
        [Ok(()), Ok(())],
    );
    assert_eq!(host.select_output(None), Ok(()));
    assert_eq!(host.select_input(None), Ok(()));
    let start = Instant::now();

    host.set_test_backend(backend(Vec::new(), Vec::new(), []));
    host.port_watch.assume_known(vec![("midiC1D0".into(), 1)]);
    host.reconnect_if_ports_changed(start);
    assert!(!host.midi_output_connected && !host.midi_input_connected());

    host.set_test_backend(backend(output_names, input_names, [Ok(()), Ok(())]));
    host.port_watch.assume_known(vec![("midiC1D0".into(), 1)]);
    host.reconnect_if_ports_changed(start + Duration::from_secs(1));
    assert!(host.midi_output_connected && host.midi_input_connected());
    assert!(host.midi_output_connected && host.midi_input_connected());
}

#[test]
fn a_gadget_port_listed_after_its_device_node_still_connects() {
    let mut host = connections(false, Vec::new(), Vec::new(), []);
    host.set_usb_midi_out_enabled(true);
    assert!(!host.midi_output_connected);
    let start = Instant::now();
    host.port_watch.assume_known(vec![("midiC1D0".into(), 1)]);
    host.reconnect_if_ports_changed(start);
    assert!(!host.midi_output_connected);

    let (output_names, input_names) = test_gadget_port_names();
    host.set_test_backend(backend(output_names, input_names, [Ok(()), Ok(())]));
    host.reconnect_if_ports_changed(start + Duration::from_secs(1));
    assert!(host.midi_output_connected && host.midi_input_connected());
}

#[test]
fn gadget_retries_reconnect_only_the_missing_input_and_keep_the_output_sink() {
    let (events, sent) = crate::runtime_handoff::channel();
    let mut host = MidiConnections::new(events, Arc::new(|_| {}), false);
    host.set_test_backend(backend(Vec::new(), Vec::new(), []));
    host.set_usb_midi_out_enabled(true);
    let start = Instant::now();
    let (output_names, input_names) = test_gadget_port_names();
    host.set_test_backend(backend(
        output_names.clone(),
        input_names.clone(),
        [Ok(()), Err("input failed".into())],
    ));
    host.reconnect_if_ports_changed(start);
    assert!(host.midi_output_connected && !host.midi_input_connected());
    let outputs_sent = sent.try_iter().count();

    host.set_test_backend(backend(
        output_names.clone(),
        input_names.clone(),
        [Err("input failed".into())],
    ));
    host.reconnect_if_ports_changed(start + Duration::from_secs(1));
    host.set_test_backend(backend(output_names, input_names, [Ok(())]));
    host.reconnect_if_ports_changed(start + Duration::from_secs(2));

    assert!(host.midi_output_connected && host.midi_input_connected());
    assert!(outputs_sent > 0);
    let events: Vec<_> = sent
        .try_iter()
        .map(|event| match event {
            MidiConnectEvent::Result(RuntimeStoreResult::MidiStatus { ok, port, .. }) => {
                Some((ok, port))
            }
            _ => None,
        })
        .collect();
    assert_eq!(
        events,
        vec![Some((true, Some(playback_runtime::MidiPortDirection::In)))],
        "only the input reports, and the output sink stays"
    );
}

#[test]
fn a_gadget_that_never_appears_stops_being_retried() {
    let mut host = connections(false, Vec::new(), Vec::new(), []);
    host.set_usb_midi_out_enabled(true);
    let start = Instant::now();
    for second in 1..=u64::from(GADGET_APPEAR_CHECKS) {
        host.reconnect_if_ports_changed(start + Duration::from_secs(second));
    }
    assert_eq!(host.gadget_appear_checks, 0);

    let (output_names, input_names) = test_gadget_port_names();
    host.set_test_backend(backend(output_names, input_names, [Ok(()), Ok(())]));
    host.reconnect_if_ports_changed(start + Duration::from_secs(60));
    assert!(!host.midi_output_connected);
}

#[test]
fn usb_midi_switches_live_between_the_gadget_and_remembered_host_ports() {
    let (mut output_names, mut input_names) = test_gadget_port_names();
    output_names.push("Keyboard".into());
    input_names.push("Keyboard".into());
    let mut host = connections(
        false,
        output_names.clone(),
        input_names.clone(),
        [Ok(()), Ok(())],
    );
    assert_eq!(host.select_output(Some("name:Keyboard".into())), Ok(()));
    assert_eq!(host.select_input(Some("name:Keyboard".into())), Ok(()));

    host.set_test_backend(backend(
        output_names.clone(),
        input_names.clone(),
        [Ok(()), Ok(())],
    ));
    host.set_usb_midi_out_enabled(true);
    assert!(host.midi_output_connected && host.midi_input_connected());
    assert_eq!(host.host_midi_output_id.as_deref(), Some("name:Keyboard"));

    host.set_test_backend(backend(output_names, input_names, [Ok(()), Ok(())]));
    host.set_usb_midi_out_enabled(false);
    assert!(host.midi_output_connected && host.midi_input_connected());
    assert_eq!(host.host_midi_input_id.as_deref(), Some("name:Keyboard"));
}

#[test]
fn midi_requests_answer_later_through_the_connection_worker() {
    let (output_names, input_names) = test_gadget_port_names();
    let mut host = MidiHost::new(Arc::new(|_| {}), true);
    host.set_test_backend(output_names, input_names, [Ok(()), Ok(())]);

    assert!(
        host.request(&request(RuntimePlatformEffect::MidiSelectOutput {
            id: None
        }))
    );
    assert!(
        host.request(&request(RuntimePlatformEffect::MidiSelectInput {
            id: None
        }))
    );
    assert!(!host.request(&request(RuntimePlatformEffect::MidiPanic)));
    host.sync_worker();

    assert!(matches!(
        host.drain_results().as_slice(),
        [
            HostMessage::RuntimeResult {
                result: RuntimeStoreResult::MidiStatus { ok: true, .. },
            },
            HostMessage::RuntimeResult {
                result: RuntimeStoreResult::MidiStatus { ok: true, .. },
            }
        ]
    ));
}

#[test]
fn input_callback_places_its_thread_once_and_forwards_every_message() {
    static PLACEMENTS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    fn count_placement() {
        PLACEMENTS.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    }
    let received = Arc::new(std::sync::Mutex::new(Vec::new()));
    let sink = received.clone();
    let mut callback = super::connections::input_callback(
        Arc::new(move |bytes| sink.lock().unwrap().push(bytes)),
        count_placement,
    );
    for message in [[0xF8], [0xFA], [0xF8]] {
        callback(0, &message, &mut ());
    }
    assert_eq!(PLACEMENTS.load(std::sync::atomic::Ordering::SeqCst), 1);
    assert_eq!(
        *received.lock().unwrap(),
        vec![vec![0xF8], vec![0xFA], vec![0xF8]]
    );
}

#[test]
fn a_gadget_rebuilt_under_another_card_number_reconnects_its_output() {
    let (output_names, input_names) = test_gadget_port_names();
    let mut host = connections(true, output_names, input_names.clone(), [Ok(()), Ok(())]);
    assert_eq!(host.select_output(None), Ok(()));
    assert_eq!(host.select_input(None), Ok(()));
    let before = host.midi_output_port.clone();

    let rebuilt = vec![
        "MIDI Through Port-0".to_string(),
        "Octessera MIDI:Octessera MIDI 24:0".to_string(),
    ];
    host.set_test_backend(backend(rebuilt, input_names, [Ok(()), Ok(())]));
    host.port_watch.assume_known(vec![("midiC9D0".into(), 1)]);
    host.reconnect_if_ports_changed(Instant::now());

    assert!(host.midi_output_connected);
    assert_ne!(host.midi_output_port, before);
}

#[test]
fn a_port_list_answers_with_its_request_id() {
    let (output_names, input_names) = test_gadget_port_names();
    let mut host = connections(true, output_names, input_names, []);
    let answer = host.handle_request(&request(RuntimePlatformEffect::MidiListInputsRequest));
    assert!(matches!(
        answer,
        Some(RuntimeStoreResult::Identified { result, request_id, revision: Some(7) })
            if request_id == "midi-request"
                && matches!(*result, RuntimeStoreResult::MidiListInputsResult { .. })
    ));
}

#[test]
fn a_port_list_names_repeated_host_ports_apart_and_leaves_out_the_gadget() {
    let outputs = ["Synth 20:0", "f_midi 21:0", "Drums 24:0", "Synth 20:0"].map(String::from);
    let mut host = connections(false, outputs, [], []);
    let answer = host.handle_request(&request(RuntimePlatformEffect::MidiListOutputsRequest));
    let Some(RuntimeStoreResult::Identified { result, .. }) = answer else {
        panic!("unidentified answer {answer:?}");
    };
    let port = |id: &str, name: &str| MidiPort {
        id: id.into(),
        name: name.into(),
    };
    assert_eq!(
        *result,
        RuntimeStoreResult::MidiListOutputsResult {
            outputs: vec![
                port("name:Synth 20:0", "Synth 20:0"),
                port("name:Drums 24:0", "Drums 24:0"),
                port("name:Synth 20:0#1", "Synth 20:0"),
            ],
        }
    );
}

#[test]
fn a_failed_port_list_answers_with_its_request_id() {
    let (output_names, input_names) = test_gadget_port_names();
    let mut host = connections(true, output_names, input_names, []);
    let mut failing = backend(Vec::new(), Vec::new(), []);
    failing.input_list_error = Some("sequencer unavailable".into());
    host.set_test_backend(failing);
    let answer = host.handle_request(&request(RuntimePlatformEffect::MidiListInputsRequest));
    let Some(RuntimeStoreResult::Identified {
        result,
        request_id,
        revision: Some(7),
    }) = answer
    else {
        panic!("unidentified answer {answer:?}");
    };
    assert_eq!(request_id, "midi-request");
    assert!(matches!(
        *result,
        RuntimeStoreResult::RuntimeFailure { error }
            if error.request_id.as_deref() == Some("midi-request")
                && error.message.as_deref() == Some("sequencer unavailable")
    ));
}
