//! Switching USB MIDI on counts as a pick of both directions, so the gadget's report answers it.
use super::audio_restart_persistence::{back, enter_edit, press, turn};
use super::device_config_apply::{board_runner, commit_setting};
use super::*;
use crate::{MidiPortDirection, RuntimePlatformRequest};

fn status(runner: &mut NativeRunner, port: MidiPortDirection, ok: bool) {
    runner
        .send(HostMessage::RuntimeResult {
            result: RuntimeStoreResult::MidiStatus {
                ok,
                message: (!ok).then(|| "USB MIDI gadget output not found".into()),
                selected_out_id: None,
                selected_in_id: None,
                port: Some(port),
            },
        })
        .unwrap();
}

fn toast(runner: &NativeRunner) -> String {
    runner.display.toast.as_ref().unwrap().message.clone()
}

fn answered_runner() -> NativeRunner {
    let mut runner = board_runner(false);
    status(&mut runner, MidiPortDirection::Out, true);
    status(&mut runner, MidiPortDirection::In, true);
    runner
}

/// A gadget direction the host never sees after USB MIDI switches on reads as a failed pick, not
/// a lost port.
#[test]
fn a_gadget_that_never_appears_after_usb_midi_switches_on_reads_as_a_failed_pick() {
    let mut runner = answered_runner();
    commit_setting(&mut runner, "usb.midiOutEnabled", 1);
    assert!(runner.audio_io.usb_midi_out_enabled);
    status(&mut runner, MidiPortDirection::Out, false);
    assert_eq!(toast(&runner), "MIDI Out failed");
}

/// USB MIDI turned on and back off before the edit ends, with Main or Back, switches nothing, so
/// no pick waits: a later failed reconnect reads as a lost port.
#[test]
fn usb_midi_turned_on_and_back_within_one_edit_leaves_no_pick_waiting() {
    for finish_with_back in [false, true] {
        let mut runner = answered_runner();
        enter_edit(&mut runner, "usb.midiOutEnabled");
        turn(&mut runner, 1);
        turn(&mut runner, -1);
        if finish_with_back {
            back(&mut runner);
        } else {
            press(&mut runner);
        }
        assert!(!runner.audio_io.usb_midi_out_enabled);
        status(&mut runner, MidiPortDirection::Out, false);
        assert_eq!(toast(&runner), "MIDI Out lost", "back {finish_with_back}");
    }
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
    status(&mut runner, MidiPortDirection::Out, true);
    status(&mut runner, MidiPortDirection::In, true);
    status(&mut runner, MidiPortDirection::Out, false);
    assert_eq!(toast(&runner), "MIDI Out failed");
}
