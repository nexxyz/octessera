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
