//! A Load System that turns USB MIDI on asks for the saved ports before the switch, and the
//! gadget's report after it still answers a pick.
use super::device_config_apply::board_runner;
use super::*;
use crate::{MidiPortDirection, RuntimePlatformRequest};

fn status(runner: &mut NativeRunner, port: MidiPortDirection, ok: bool, answers_pick: bool) {
    runner
        .send(HostMessage::RuntimeResult {
            result: RuntimeStoreResult::MidiStatus {
                ok,
                message: (!ok).then(|| "USB MIDI gadget output not found".into()),
                selected_out_id: None,
                selected_in_id: None,
                port: Some(port),
                answers_pick,
            },
        })
        .unwrap();
}

fn toast(runner: &NativeRunner) -> String {
    runner.display.toast.as_ref().unwrap().message.clone()
}

fn answered_runner() -> NativeRunner {
    let mut runner = board_runner(false);
    status(&mut runner, MidiPortDirection::Out, true, true);
    status(&mut runner, MidiPortDirection::In, true, true);
    runner
}

/// A Load System that turns USB MIDI on asks for the saved ports before the switch; their
/// answers and the gadget's report after the switch both answer the pick, so a gadget that never
/// appears reads as failed.
#[test]
fn a_load_system_that_turns_usb_midi_on_reads_a_missing_gadget_as_a_failed_pick() {
    let mut runner = answered_runner();
    let mut system = split_system_patch_documents(&runner.config_payload())
        .unwrap()
        .system;
    system["runtimeConfig"]["usb"]["midiOutEnabled"] = json!(true);
    let request = RuntimePlatformRequest::new(
        RuntimePlatformEffect::StoreLoadSystem,
        "load-usb-midi".into(),
        None,
    );
    runner.register_platform_request(&request);
    let messages = runner
        .send(HostMessage::RuntimeResult {
            result: RuntimeStoreResult::LoadSystemResult {
                payload: Some(system),
            }
            .with_identity(request.request_id, request.revision),
        })
        .unwrap();
    let order: Vec<&str> = effects(&messages)
        .iter()
        .filter_map(|effect| match effect {
            RuntimePlatformEffect::MidiSelectOutput { .. } => Some("select out"),
            RuntimePlatformEffect::ApplyDeviceConfig { .. } => Some("apply"),
            _ => None,
        })
        .collect();
    assert_eq!(order, vec!["select out", "apply"]);
    status(&mut runner, MidiPortDirection::Out, true, true);
    status(&mut runner, MidiPortDirection::In, true, true);
    status(&mut runner, MidiPortDirection::Out, false, true);
    assert_eq!(toast(&runner), "MIDI Out failed");
}
