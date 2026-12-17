//! Switching USB MIDI on counts as a pick of both directions: the host marks the gadget's one
//! report after the switch as a pick's answer, and a reconnect as none.
use super::audio_restart_persistence::{back, enter_edit, press, turn};
use super::device_config_apply::{board_runner, commit_setting};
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

/// A gadget direction the host never sees after USB MIDI switches on reads as a failed pick, not
/// a lost port.
#[test]
fn a_gadget_that_never_appears_after_usb_midi_switches_on_reads_as_a_failed_pick() {
    let mut runner = answered_runner();
    commit_setting(&mut runner, "usb.midiOutEnabled", 1);
    assert!(runner.audio_io.usb_midi_out_enabled);
    status(&mut runner, MidiPortDirection::Out, false, true);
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
        status(&mut runner, MidiPortDirection::Out, false, false);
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
    status(&mut runner, MidiPortDirection::Out, true, true);
    status(&mut runner, MidiPortDirection::In, true, true);
    status(&mut runner, MidiPortDirection::Out, false, true);
    assert_eq!(toast(&runner), "MIDI Out failed");
}

/// A pick answered before USB MIDI switches on, as when one comes between a restore and the
/// switch it defers, leaves the gadget's report after the switch a pick's answer.
#[test]
fn a_pick_before_a_deferred_usb_midi_switch_leaves_the_gadget_report_a_failed_pick() {
    let mut runner = answered_runner();
    runner
        .execute_platform_action(crate::native_menu::PlatformAction::MidiOutput(None))
        .unwrap();
    status(&mut runner, MidiPortDirection::Out, true, true);
    commit_setting(&mut runner, "usb.midiOutEnabled", 1);
    status(&mut runner, MidiPortDirection::Out, false, true);
    assert_eq!(toast(&runner), "MIDI Out failed");
}

/// A gadget that connects the moment USB MIDI switches on reports at once; a pick asked after it
/// that fails still reads as a failed pick, not a lost port.
#[test]
fn a_failed_pick_after_an_instant_gadget_connect_reads_as_failed() {
    let mut runner = answered_runner();
    commit_setting(&mut runner, "usb.midiOutEnabled", 1);
    status(&mut runner, MidiPortDirection::Out, true, true);
    runner
        .execute_platform_action(crate::native_menu::PlatformAction::MidiOutput(None))
        .unwrap();
    status(&mut runner, MidiPortDirection::Out, false, true);
    assert_eq!(toast(&runner), "MIDI Out failed");
}
