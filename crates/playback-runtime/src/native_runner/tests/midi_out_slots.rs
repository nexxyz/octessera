//! What MIDI slots send when one is muted or MIDI In and MIDI Out change ports.
use super::midi_drum::Rig;
use super::*;
use crate::HostMessage;

/// Muting a MIDI slot drops only that slot's notes: another slot on the same MIDI channel plays on.
#[test]
fn a_muted_midi_slot_leaves_another_slot_on_its_channel_playing() {
    let mut rig = Rig::midi_drum();
    rig.assign(2, -10);
    rig.press(2, 3);
    rig.back();
    rig.take_notes();
    let channel = rig.runner.instruments[0].midi_drum.settings.channel;
    rig.runner.instruments[1].kind = InstrumentType::Midi;
    rig.runner.instruments[1].midi_enabled = true;
    rig.runner.instruments[1].midi_channel = channel;
    rig.runner.layers[0].link.live_slot = 1;
    rig.toggle_mute();
    assert!(rig.runner.instrument_muted(0));

    rig.press(2, 3);
    let status = 0x90 | (channel - 1);
    assert!(
        rig.take_notes().iter().any(|note| note[0] == status),
        "I2 on the muted I1's channel {channel} still plays"
    );
}

/// Picking another MIDI Out ends the notes still held on the old port before the switch, so
/// nothing hangs there.
#[test]
fn picking_another_midi_out_ends_held_notes_on_the_old_port_first() {
    let mut rig = Rig::new("midi");
    rig.turn("instruments.0.midi.enabled", 1);
    rig.runner.instruments[0].note_behavior = NoteBehavior::Hold;
    rig.runtime
        .dispatch_host_message(
            HostMessage::RuntimeResult {
                result: crate::RuntimeStoreResult::MidiListOutputsResult {
                    outputs: vec![crate::MidiPort {
                        id: "out-2".into(),
                        name: "Synth".into(),
                    }],
                },
            },
            &mut rig.runner,
            &mut rig.host,
        )
        .unwrap();
    rig.hold(2, 3);
    let on = rig.take_notes();
    assert_eq!(on.len(), 1, "{on:?}");
    rig.host.effects.clear();

    rig.press_main_on("midi.output.out-2");

    assert_eq!(
        rig.take_notes(),
        vec![vec![0x80 | (on[0][0] & 0x0F), on[0][1], 64]]
    );
    assert!(rig
        .host
        .effects
        .contains(&RuntimePlatformEffect::MidiSelectOutput {
            id: Some("out-2".into())
        }));
    assert_eq!(rig.runner.held_keys.held_count(), 0);
}

fn device_input(rig: &mut Rig, input: Value) {
    rig.runtime
        .dispatch_host_message(
            HostMessage::DeviceInput {
                input,
                request_snapshot: None,
            },
            &mut rig.runner,
            &mut rig.host,
        )
        .unwrap();
}

/// A MIDI slot sending over the USB MIDI gadget, its MIDI Host port unpicked, holding one note.
fn usb_midi_rig_holding_a_note() -> (Rig, Vec<u8>) {
    usb_midi_rig_playing(NoteBehavior::Hold)
}

/// A USB MIDI note on the computer's port: held, or a One-Shot whose Gate note-off still waits.
fn usb_midi_rig_playing(note_behavior: NoteBehavior) -> (Rig, Vec<u8>) {
    let mut rig = Rig::new("midi");
    rig.turn("instruments.0.midi.enabled", 1);
    rig.runner.instruments[0].note_behavior = note_behavior;
    rig.runner.midi.output_id = None;
    rig.runner.audio_io.usb_data_role_available = true;
    rig.runner.audio_io.jack_audio_required = true;
    rig.runner.audio_io.usb_midi_out_enabled = true;
    rig.runner.rebuild_menu();
    device_input(&mut rig, json!({ "type": "other" }));
    if note_behavior == NoteBehavior::Hold {
        rig.hold(2, 3);
    } else {
        rig.press(2, 3);
    }
    let on = rig.take_notes();
    assert_eq!(on.len(), 1, "{on:?}");
    (rig, on[0].clone())
}

/// Turning USB MIDI off ends the notes held on it first, as a MIDI Out pick does, so nothing
/// hangs on the computer it plays.
#[test]
fn turning_usb_midi_off_ends_held_notes_on_it_first() {
    let (mut rig, on) = usb_midi_rig_holding_a_note();

    rig.turn("usb.midiOutEnabled", -1);

    assert!(!rig.runner.audio_io.usb_midi_out_enabled);
    assert_eq!(
        rig.take_notes(),
        vec![vec![0x80 | (on[0] & 0x0F), on[1], 64]]
    );
    assert_eq!(rig.runner.held_keys.held_count(), 0);
}

/// Switching USB Role to Host turns USB MIDI off with it, so it ends the notes held there first
/// too.
#[test]
fn switching_usb_role_to_host_ends_held_notes_on_usb_midi_first() {
    let (mut rig, on) = usb_midi_rig_holding_a_note();

    assert!(rig.runner.menu.focus_item_key("usb.dataRole"));
    device_input(&mut rig, json!({ "type": "encoder_press", "id": "main" }));
    device_input(
        &mut rig,
        json!({ "type": "encoder_turn", "delta": 1, "id": "main" }),
    );
    device_input(&mut rig, json!({ "type": "encoder_press", "id": "main" }));

    assert!(rig.runner.audio_io.usb_data_role.is_host());
    assert_eq!(
        rig.take_notes(),
        vec![vec![0x80 | (on[0] & 0x0F), on[1], 64]]
    );
    assert_eq!(rig.runner.held_keys.held_count(), 0);
}

/// A One-Shot's Gate note-off still waiting when another MIDI Out is picked goes out at the pick,
/// to the port its note went to, not later to the new one.
#[test]
fn picking_another_midi_out_sends_a_waiting_gate_note_off_to_the_old_port() {
    let mut rig = Rig::new("midi");
    rig.turn("instruments.0.midi.enabled", 1);
    rig.runner.instruments[0].note_behavior = NoteBehavior::Oneshot;
    rig.runtime
        .dispatch_host_message(
            HostMessage::RuntimeResult {
                result: crate::RuntimeStoreResult::MidiListOutputsResult {
                    outputs: vec![crate::MidiPort {
                        id: "out-2".into(),
                        name: "Synth".into(),
                    }],
                },
            },
            &mut rig.runner,
            &mut rig.host,
        )
        .unwrap();
    rig.press(2, 3);
    let on = rig.take_notes();
    assert_eq!(on.len(), 1, "the Gate holds the note: {on:?}");
    assert!(
        rig.runtime.has_scheduled_midi(),
        "its note-off waits for the Gate"
    );

    rig.press_main_on("midi.output.out-2");

    assert_eq!(
        rig.take_notes(),
        vec![vec![0x80 | (on[0][0] & 0x0F), on[0][1], 64]]
    );
    assert!(
        !rig.runtime.has_scheduled_midi(),
        "nothing waits to reach the new port"
    );
}

/// Turning USB MIDI off sends a Gate note-off still waiting at once, to the port its note went
/// to; an HDMI audio toggle moves no MIDI port and leaves it waiting.
#[test]
fn only_a_usb_midi_switch_sends_a_waiting_gate_note_off_early() {
    let (mut rig, on) = usb_midi_rig_playing(NoteBehavior::Oneshot);
    assert!(
        rig.runtime.has_scheduled_midi(),
        "the Gate holds the note-off"
    );
    rig.turn("audioOutputs.hdmi", 1);
    assert!(rig.take_notes().is_empty());
    assert!(rig.runtime.has_scheduled_midi());

    rig.turn("usb.midiOutEnabled", -1);
    assert_eq!(
        rig.take_notes(),
        vec![vec![0x80 | (on[0] & 0x0F), on[1], 64]]
    );
    assert!(!rig.runtime.has_scheduled_midi());
}

/// Load System that turns USB MIDI off ends the notes held there first, as the USB MIDI row does.
#[test]
fn load_system_turning_usb_midi_off_ends_held_notes_on_it_first() {
    let (mut rig, on) = usb_midi_rig_holding_a_note();
    let mut system = crate::split_system_patch_documents(&rig.runner.config_payload())
        .unwrap()
        .system;
    system["runtimeConfig"]["usb"]["midiOutEnabled"] = json!(false);
    let request = crate::RuntimePlatformRequest::new(
        RuntimePlatformEffect::StoreLoadSystem,
        "load-system".into(),
        None,
    );
    rig.runner.register_platform_request(&request);
    rig.runtime
        .dispatch_host_message(
            HostMessage::RuntimeResult {
                result: crate::RuntimeStoreResult::LoadSystemResult {
                    payload: Some(system),
                }
                .with_identity(request.request_id, request.revision),
            },
            &mut rig.runner,
            &mut rig.host,
        )
        .unwrap();

    assert!(!rig.runner.audio_io.usb_midi_out_enabled);
    assert_eq!(
        rig.take_notes(),
        vec![vec![0x80 | (on[0] & 0x0F), on[1], 64]]
    );
    assert_eq!(rig.runner.held_keys.held_count(), 0);
}

/// The echo guard is armed only while MIDI In and MIDI Out are the same device, the only way
/// Octessera's own notes can come straight back.
#[test]
fn the_echo_guard_is_armed_only_while_midi_in_and_out_are_the_same_device() {
    let mut rig = Rig::new("midi");
    let mut host_picks = |input: Option<&str>| {
        rig.runtime
            .dispatch_host_message(
                HostMessage::RuntimeResult {
                    result: crate::RuntimeStoreResult::MidiStatus {
                        ok: true,
                        message: None,
                        selected_out_id: Some("out-1".into()),
                        selected_in_id: input.map(String::from),
                    },
                },
                &mut rig.runner,
                &mut rig.host,
            )
            .unwrap();
        rig.runtime.config().midi_echo_guard
    };
    assert!(!host_picks(None), "no MIDI In");
    assert!(!host_picks(Some("pads")), "another device");
    assert!(host_picks(Some("out-1")), "the same device");
}

/// Most USB MIDI gear names its In and Out alike, so a same-named pair is one device, even as the
/// second of two such devices.
#[test]
fn the_echo_guard_takes_a_same_named_in_and_out_as_one_device() {
    let mut rig = Rig::new("midi");
    let mut host_picks = |output: &str, input: &str| {
        rig.runtime
            .dispatch_host_message(
                HostMessage::RuntimeResult {
                    result: crate::RuntimeStoreResult::MidiStatus {
                        ok: true,
                        message: None,
                        selected_out_id: Some(output.into()),
                        selected_in_id: Some(input.into()),
                    },
                },
                &mut rig.runner,
                &mut rig.host,
            )
            .unwrap();
        rig.runtime.config().midi_echo_guard
    };
    assert!(host_picks("name:Synth", "name:Synth#1"));
    assert!(host_picks("name:Synth#2", "name:Synth"));
    assert!(!host_picks("name:Synth", "name:Pads"));
    assert!(!host_picks("name:Synth", "name:Synth Pro"));
}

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
