//! The MIDI Out and MIDI In picker lists: the picked port's mark, the pick toasts, and a pick,
//! reconnect or Panic the host fails.
use super::midi_drum::Rig;
use crate::{HostMessage, MidiPortDirection};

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

/// A pick's answer from the host, or a Panic's status when there is no port.
fn midi_status(rig: &mut Rig, port: Option<MidiPortDirection>, ok: bool, out: &str, input: &str) {
    host_status(rig, port, ok, false, (out, input));
}

fn host_status(
    rig: &mut Rig,
    port: Option<MidiPortDirection>,
    ok: bool,
    reconnect: bool,
    (out, input): (&str, &str),
) {
    answer(
        rig,
        crate::RuntimeStoreResult::MidiStatus {
            ok,
            message: (!ok).then(|| "port busy".into()),
            selected_out_id: Some(out.into()),
            selected_in_id: Some(input.into()),
            port,
            answers_pick: port.is_some() && !reconnect,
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

/// A port list refresh is no connect: a failed pick's list stays unmarked through it, and the
/// mark comes back when a status says that port connected.
#[test]
fn a_failed_picks_list_stays_unmarked_through_a_port_list_refresh_until_it_connects() {
    let mut rig = midi_ports_rig();
    let ports = rig.runner.midi_outputs.clone();
    for port in [MidiPortDirection::Out, MidiPortDirection::In] {
        midi_status(&mut rig, Some(port), false, "out-2", "out-2");
        answer(
            &mut rig,
            crate::RuntimeStoreResult::MidiListOutputsResult {
                outputs: ports.clone(),
            },
        );
        answer(
            &mut rig,
            crate::RuntimeStoreResult::MidiListInputsResult {
                inputs: ports.clone(),
            },
        );
        let key = match port {
            MidiPortDirection::Out => "midi.output.out-2",
            MidiPortDirection::In => "midi.input.out-2",
        };
        assert!(!picked(&rig, key), "{port:?} after a list refresh");
        host_status(&mut rig, Some(port), true, true, ("out-2", "out-2"));
        assert!(picked(&rig, key), "{port:?} after it connects");
    }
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

/// A MIDI In the host fails to reconnect says MIDI In is lost and keeps its mark, even right
/// after a MIDI Out pick; that pick's own answer then marks MIDI Out.
#[test]
fn an_in_reconnect_failure_blames_only_the_in() {
    let mut rig = midi_ports_rig();
    rig.press_main_on("midi.output.out-2");
    host_status(
        &mut rig,
        Some(MidiPortDirection::In),
        false,
        true,
        ("out-1", "out-1"),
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

/// A failed status that answers a pick, a selection or the gadget's report after USB MIDI
/// switches on, reads failed and unmarks its list; any other failure reads lost and keeps the
/// mark; an ok status of either kind marks the list again.
#[test]
fn a_status_maps_to_its_toast_and_mark_by_whether_it_answers_a_pick() {
    let out = Some(MidiPortDirection::Out);
    for (answers_pick, toast_text, marked) in [
        (true, "MIDI Out failed", false),
        (false, "MIDI Out lost", true),
    ] {
        let mut rig = midi_ports_rig();
        host_status(&mut rig, out, false, !answers_pick, ("out-1", "out-1"));
        assert_eq!(toast(&rig), toast_text);
        assert_eq!(picked(&rig, "midi.output.out-1"), marked, "{toast_text}");
    }
    for answers_pick in [true, false] {
        let mut rig = midi_ports_rig();
        host_status(&mut rig, out, false, false, ("out-1", "out-1"));
        host_status(&mut rig, out, false, true, ("out-1", "out-1"));
        assert!(!picked(&rig, "midi.output.out-1"));
        host_status(&mut rig, out, true, !answers_pick, ("out-1", "out-1"));
        assert!(
            picked(&rig, "midi.output.out-1"),
            "answers pick {answers_pick}"
        );
    }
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
