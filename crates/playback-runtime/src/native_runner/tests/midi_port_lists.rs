//! The MIDI Out and MIDI In picker lists: the picked port's mark, the pick toasts and a pick the
//! host fails to connect.
use super::midi_drum::Rig;
use crate::HostMessage;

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

fn midi_status(rig: &mut Rig, ok: bool, out: &str, input: &str) {
    answer(
        rig,
        crate::RuntimeStoreResult::MidiStatus {
            ok,
            message: (!ok).then(|| "port busy".into()),
            selected_out_id: Some(out.into()),
            selected_in_id: Some(input.into()),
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
    midi_status(&mut rig, true, "out-2", "out-1");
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
    midi_status(&mut rig, false, "out-2", "out-1");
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
    midi_status(&mut rig, true, "out-2", "out-2");
    assert_eq!(toast(&rig), "MIDI In: Synth");
    assert!(picked(&rig, "midi.input.out-2"));
    assert!(!picked(&rig, "midi.output.out-2"));
}

/// A Panic the host fails to send is no pick: both lists keep their marks and no pick toast
/// shows.
#[test]
fn a_failed_panic_keeps_the_port_marks() {
    let mut rig = midi_ports_rig();
    rig.runner
        .execute_platform_action(crate::native_menu::PlatformAction::MidiPanic)
        .unwrap();
    midi_status(&mut rig, false, "out-1", "out-1");
    assert_eq!(toast(&rig), "MIDI panic sent");
    assert!(picked(&rig, "midi.output.out-1"));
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
