use super::connections::MidiConnections;
use super::port_identity::{
    host_midi_port_names, is_usb_gadget_midi_name, resolve_selected_port_id,
};
use super::test_backend::TestMidiBackend;
use super::MidiHost;
use playback_runtime::{
    midi_port_ids, HostMessage, MidiPortFinder, RuntimePlatformEffect, RuntimePlatformRequest,
    RuntimeStoreResult,
};
use std::sync::Arc;

fn finder() -> MidiPortFinder {
    MidiPortFinder::default()
}

fn resolve_port_id(requested: &str, ids: &[String]) -> Option<String> {
    finder().find_and_note(requested, ids)
}

#[test]
fn usb_gadget_midi_names_include_kernel_f_midi_port() {
    assert!(is_usb_gadget_midi_name("f_midi"));
    assert!(is_usb_gadget_midi_name("f_midi 20:0"));
    assert!(is_usb_gadget_midi_name("Octessera MIDI"));
    assert!(is_usb_gadget_midi_name(
        "Octessera MIDI:Octessera MIDI 20:0"
    ));
    assert!(!is_usb_gadget_midi_name("Midi Through Port-0"));
    assert!(!is_usb_gadget_midi_name("Octessera Controller"));
    assert!(!is_usb_gadget_midi_name("UAC2 Gadget MIDI"));
    assert!(!is_usb_gadget_midi_name("MIDI Gadget"));
    assert!(!is_usb_gadget_midi_name("Generic Gadget MIDI"));
    assert!(!is_usb_gadget_midi_name("USB MIDI Controller"));
}

#[test]
fn host_lists_filter_recognized_gadget_ports_in_both_directions() {
    let output = vec![
        "Host Output".into(),
        "f_midi 20:0".into(),
        "Octessera MIDI:Octessera MIDI 20:0".into(),
    ];
    assert_eq!(host_midi_port_names(&output), vec!["Host Output"]);
    assert_eq!(
        midi_port_ids(&host_midi_port_names(&output)),
        vec!["name:Host Output"]
    );
    let input = vec![
        "Host Input".into(),
        "f_midi".into(),
        "Octessera MIDI".into(),
    ];
    assert_eq!(host_midi_port_names(&input), vec!["Host Input"]);
    assert_eq!(
        midi_port_ids(&host_midi_port_names(&input)),
        vec!["name:Host Input"]
    );
}

#[test]
fn port_ids_are_stable_for_reordered_unique_names() {
    let first = midi_port_ids(&["MIDI Through".into(), "Octessera MIDI".into()]);
    let second = midi_port_ids(&["Octessera MIDI".into(), "MIDI Through".into()]);
    assert_eq!(first[0], "name:MIDI Through");
    assert_eq!(first[1], "name:Octessera MIDI");
    assert_eq!(second[0], "name:Octessera MIDI");
    assert_eq!(second[1], "name:MIDI Through");
}

#[test]
fn host_selection_requires_an_exact_stable_identity() {
    let ids = midi_port_ids(&["MIDI Through".into(), "Octessera MIDI".into()]);
    assert_eq!(
        resolve_port_id("name:MIDI Through", &ids).unwrap(),
        "name:MIDI Through"
    );
    assert!(resolve_port_id("name:missing", &ids).is_none());
}

#[test]
fn host_selection_survives_a_changed_alsa_client_number() {
    let ids = midi_port_ids(&[
        "Keys:Keys MIDI 1 24:0".into(),
        "Pads:Pads MIDI 1 28:0".into(),
    ]);
    assert_eq!(
        resolve_port_id("name:Keys:Keys MIDI 1 20:0", &ids).unwrap(),
        "name:Keys:Keys MIDI 1 24:0"
    );
    assert_eq!(
        resolve_port_id("name:Pads:Pads MIDI 1 28:0", &ids).unwrap(),
        "name:Pads:Pads MIDI 1 28:0"
    );
    assert!(resolve_port_id("name:Drums:Drums MIDI 1 20:0", &ids).is_none());
}

#[test]
fn a_hash_in_a_device_name_does_not_stop_the_alsa_client_number_matching() {
    let ids = midi_port_ids(&["Pad #1:Pad #1 MIDI 1 24:0".into()]);
    assert_eq!(
        resolve_port_id("name:Pad #1:Pad #1 MIDI 1 20:0", &ids).unwrap(),
        "name:Pad #1:Pad #1 MIDI 1 24:0"
    );
}

#[test]
fn gadget_input_auto_selection_uses_the_gadget_endpoint() {
    let names = vec!["Host Input".into(), "f_midi 20:0".into()];
    let ids = midi_port_ids(&names);
    assert_eq!(
        resolve_selected_port_id(None, &names, &ids, true, "input", &mut finder()).unwrap(),
        Some("name:f_midi 20:0".into())
    );
}

#[test]
fn gadget_endpoint_missing_reports_the_required_direction() {
    let names = vec!["Host Input".into()];
    let ids = midi_port_ids(&names);
    for (direction, message) in [
        ("input", "USB MIDI gadget input not found"),
        ("output", "USB MIDI gadget output not found"),
    ] {
        assert_eq!(
            resolve_selected_port_id(
                Some("name:Host Input"),
                &names,
                &ids,
                true,
                direction,
                &mut finder()
            ),
            Err(message.into())
        );
    }
}

#[test]
fn normal_host_input_selection_stays_requested() {
    let names = vec!["Host Input".into(), "f_midi 20:0".into()];
    let ids = midi_port_ids(&names);
    assert_eq!(
        resolve_selected_port_id(
            Some("name:Host Input"),
            &names,
            &ids,
            false,
            "input",
            &mut finder()
        )
        .unwrap(),
        Some("name:Host Input".into())
    );
}

#[test]
fn gadget_selection_takes_precedence_for_input_and_output() {
    let names = vec!["Host Port".into(), "Octessera MIDI".into()];
    let ids = midi_port_ids(&names);
    for direction in ["input", "output"] {
        assert_eq!(
            resolve_selected_port_id(
                Some("name:Host Port"),
                &names,
                &ids,
                true,
                direction,
                &mut finder()
            )
            .unwrap(),
            Some("name:Octessera MIDI".into())
        );
    }
}

fn select(host: &mut MidiHost, effect: RuntimePlatformEffect) {
    assert!(host.request(&RuntimePlatformRequest::new(
        effect,
        "midi-request".into(),
        Some(7)
    )));
}

/// A saved port listed under a new ALSA address is reported, and then remembered, by the id the
/// port lists show, so its list marks it and a Panic status names it too.
#[test]
fn a_port_found_under_a_new_alsa_address_reports_its_listed_id() {
    let mut host = MidiHost::new(Arc::new(|_| {}), false);
    host.set_test_backend(
        ["Synth 24:0".to_string()],
        ["Keys:Keys MIDI 1 24:0".to_string()],
        [Ok(()), Ok(())],
    );
    select(
        &mut host,
        RuntimePlatformEffect::MidiSelectOutput {
            id: Some("name:Synth 20:0".into()),
        },
    );
    select(
        &mut host,
        RuntimePlatformEffect::MidiSelectInput {
            id: Some("name:Keys:Keys MIDI 1 20:0".into()),
        },
    );
    host.sync_worker();

    let last = host
        .drain_results()
        .into_iter()
        .rev()
        .find_map(|message| match message {
            HostMessage::RuntimeResult {
                result:
                    RuntimeStoreResult::MidiStatus {
                        selected_out_id,
                        selected_in_id,
                        ..
                    },
            } => Some((selected_out_id, selected_in_id)),
            _ => None,
        });
    let listed = (
        Some("name:Synth 24:0".to_string()),
        Some("name:Keys:Keys MIDI 1 24:0".to_string()),
    );
    assert_eq!(last, Some(listed.clone()));
    assert_eq!(
        (host.selected_output_id(), host.selected_input_id()),
        listed
    );
}

/// An unplugged saved port keeps its saved id, and the USB MIDI gadget never replaces the
/// remembered MIDI Gear ports.
#[test]
fn unplugged_ports_and_the_gadget_leave_the_saved_ids_alone() {
    let backend = |names: &[&str]| TestMidiBackend {
        output_names: names.iter().map(|name| (*name).to_string()).collect(),
        input_names: names.iter().map(|name| (*name).to_string()).collect(),
        selection_results: [Ok(()), Ok(())].into_iter().collect(),
        input_list_error: None,
    };
    let saved = || Some("name:Synth 20:0".to_string());
    for (midi_to_computer, names) in [(false, Vec::new()), (true, vec!["Octessera MIDI"])] {
        let (events, _) = crate::runtime_handoff::channel();
        let mut host = MidiConnections::new(events, Arc::new(|_| {}), midi_to_computer);
        host.set_test_backend(backend(&names));
        assert_eq!(host.select_output(saved()), Ok(()));
        assert_eq!(host.select_input(saved()), Ok(()));
        assert_eq!(host.midi_output_connected, midi_to_computer);
        assert_eq!(
            (
                host.host_midi_output_id.clone(),
                host.host_midi_input_id.clone()
            ),
            (saved(), saved())
        );
    }
}
