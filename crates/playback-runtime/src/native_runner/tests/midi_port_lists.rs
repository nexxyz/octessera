//! The MIDI Out and MIDI In picker lists: the picked port's mark, the pick toasts, and a pick,
//! reconnect or Panic the host fails.
use super::midi_drum::Rig;
use crate::{CoreRunner, HostMessage, MidiPortDirection};

fn midi_ports_rig() -> Rig {
    let mut rig = Rig::new("midi");
    let ports = vec![
        crate::MidiPort {
            id: "out-1".into(),
            name: "Pads".into(),
        },
        crate::MidiPort {
            id: "out-2".into(),
            name: "Synth".into(),
        },
    ];
    for result in [
        crate::RuntimeStoreResult::MidiListOutputsResult {
            outputs: ports.clone(),
        },
        crate::RuntimeStoreResult::MidiListInputsResult { inputs: ports },
    ] {
        answer(&mut rig, result);
    }
    rig
}

fn answer(rig: &mut Rig, result: crate::RuntimeStoreResult) {
    rig.runtime
        .dispatch_host_message(
            HostMessage::RuntimeResult { result },
            &mut rig.runner,
            &mut rig.host,
        )
        .unwrap();
}

fn midi_status(rig: &mut Rig, port: Option<MidiPortDirection>, ok: bool, out: &str, input: &str) {
    answer(
        rig,
        crate::RuntimeStoreResult::MidiStatus {
            ok,
            message: (!ok).then(|| "port busy".into()),
            selected_out_id: Some(out.into()),
            selected_in_id: Some(input.into()),
            port,
        },
    );
}

fn picked(rig: &Rig, key: &str) -> bool {
    rig.runner.menu.item_for_key(key).unwrap().pick == crate::native_menu::NativeMenuPick::Active
}

fn toast(rig: &Rig) -> String {
    rig.runner.display.toast.as_ref().unwrap().message.clone()
}

/// The MIDI Out and MIDI In lists mark the port picked, as the other picker lists mark their
/// entry, and a pick toasts the port it picked.
#[test]
fn midi_port_lists_mark_the_picked_port_and_a_pick_toasts_it() {
    let mut rig = midi_ports_rig();
    assert!(picked(&rig, "midi.output.out-1"));
    assert!(!picked(&rig, "midi.output.out-2"));

    rig.press_main_on("midi.output.out-2");
    assert_eq!(toast(&rig), "MIDI Out: Synth");
    midi_status(
        &mut rig,
        Some(MidiPortDirection::Out),
        true,
        "out-2",
        "out-1",
    );
    assert!(picked(&rig, "midi.output.out-2"));
    assert!(!picked(&rig, "midi.output.out-1"));
    assert!(picked(&rig, "midi.input.out-1"));

    rig.press_main_on("midi.input.none");
    assert_eq!(toast(&rig), "MIDI In off");
}

/// A pick the host fails to connect toasts so and leaves its own list unmarked; the other list
/// keeps its mark, and a later pick there is not taken for a failure while the Out one stands.
#[test]
fn a_failed_pick_unmarks_only_its_own_list() {
    let mut rig = midi_ports_rig();
    rig.press_main_on("midi.output.out-2");
    midi_status(
        &mut rig,
        Some(MidiPortDirection::Out),
        false,
        "out-2",
        "out-1",
    );
    assert_eq!(toast(&rig), "MIDI Out failed");
    assert!(!picked(&rig, "midi.output.out-1"));
    assert!(!picked(&rig, "midi.output.out-2"));
    assert!(picked(&rig, "midi.input.out-1"));

    rig.press_main_on("midi.input.out-2");
    assert_eq!(
        toast(&rig),
        "MIDI Out failed",
        "the first press closes the error page"
    );
    rig.press_main_on("midi.input.out-2");
    midi_status(
        &mut rig,
        Some(MidiPortDirection::In),
        true,
        "out-2",
        "out-2",
    );
    assert_eq!(toast(&rig), "MIDI In: Synth");
    assert!(picked(&rig, "midi.input.out-2"));
    assert!(!picked(&rig, "midi.output.out-2"));
}

/// A Panic the host fails to send says so and is no pick: both lists keep their marks.
#[test]
fn a_failed_panic_keeps_the_port_marks() {
    let mut rig = midi_ports_rig();
    rig.runner
        .execute_platform_action(crate::native_menu::PlatformAction::MidiPanic)
        .unwrap();
    midi_status(&mut rig, None, false, "out-1", "out-1");
    assert_eq!(toast(&rig), "MIDI panic failed");
    assert!(picked(&rig, "midi.output.out-1"));
    assert!(picked(&rig, "midi.input.out-1"));
}

/// A MIDI In the host fails to reconnect while a MIDI Out pick waits says MIDI In is lost and
/// keeps its mark; the Out pick's own answer still counts as that pick's.
#[test]
fn an_in_reconnect_failure_while_an_out_pick_waits_blames_only_the_in() {
    let mut rig = midi_ports_rig();
    rig.press_main_on("midi.output.out-2");
    midi_status(
        &mut rig,
        Some(MidiPortDirection::In),
        false,
        "out-1",
        "out-1",
    );
    assert_eq!(toast(&rig), "MIDI In lost");
    assert!(picked(&rig, "midi.input.out-1"));
    assert!(picked(&rig, "midi.output.out-1"));

    rig.press_main_on("midi.output.out-2");
    rig.press_main_on("midi.output.out-2");
    midi_status(
        &mut rig,
        Some(MidiPortDirection::Out),
        true,
        "out-2",
        "out-1",
    );
    assert_eq!(toast(&rig), "MIDI Out: Synth");
    assert!(picked(&rig, "midi.output.out-2"));
    assert!(picked(&rig, "midi.input.out-1"));
}

/// The saved ports a System load asks the host for are picks: a failed answer toasts and unmarks
/// its list as a failed pick does, not as a lost port.
#[test]
fn a_saved_port_the_host_fails_to_connect_after_a_load_reads_as_a_failed_pick() {
    let mut rig = midi_ports_rig();
    rig.runner.apply_midi_payload(
        &crate::native_runner::RuntimeConfigDto::from_value(&serde_json::json!({
            "midi": { "outId": "out-2" }
        }))
        .unwrap(),
    );
    midi_status(
        &mut rig,
        Some(MidiPortDirection::Out),
        false,
        "out-2",
        "out-1",
    );
    assert_eq!(toast(&rig), "MIDI Out failed");
    assert!(!picked(&rig, "midi.output.out-2"));
    midi_status(
        &mut rig,
        Some(MidiPortDirection::In),
        true,
        "out-2",
        "out-1",
    );
    assert!(picked(&rig, "midi.input.out-1"));
}

/// A MIDI In list answer clears only the MIDI In list error it may have shown, not another
/// runtime error.
#[test]
fn a_midi_in_list_answer_leaves_other_runtime_errors_shown() {
    let mut rig = Rig::new("midi");
    let other = super::super::NativeRuntimeErrorPresentation {
        title: "RECORDING".into(),
        lines: vec!["Disk full".into()],
    };
    rig.runner.display.runtime_error_presentation = Some(other.clone());
    rig.runtime
        .dispatch_host_message(
            HostMessage::RuntimeResult {
                result: crate::RuntimeStoreResult::MidiListInputsResult { inputs: vec![] },
            },
            &mut rig.runner,
            &mut rig.host,
        )
        .unwrap();
    assert_eq!(rig.runner.display.runtime_error_presentation, Some(other));
}

/// Switching USB MIDI on counts as a pick of both directions: a gadget direction the host never
/// sees reads as a failed pick, not a lost port.
#[test]
fn a_gadget_that_never_appears_after_usb_midi_switches_on_reads_as_a_failed_pick() {
    let mut runner = super::device_config_apply::board_runner(false);
    let status = |runner: &mut crate::NativeRunner, port, ok| {
        runner
            .send(HostMessage::RuntimeResult {
                result: crate::RuntimeStoreResult::MidiStatus {
                    ok,
                    message: (!ok).then(|| "USB MIDI gadget output not found".into()),
                    selected_out_id: None,
                    selected_in_id: None,
                    port: Some(port),
                },
            })
            .unwrap();
    };
    status(&mut runner, MidiPortDirection::Out, true);
    status(&mut runner, MidiPortDirection::In, true);
    super::device_config_apply::commit_setting(&mut runner, "usb.midiOutEnabled", 1);
    assert!(runner.audio_io.usb_midi_out_enabled);
    status(&mut runner, MidiPortDirection::Out, false);
    assert_eq!(
        runner.display.toast.as_ref().unwrap().message,
        "MIDI Out failed"
    );
}
