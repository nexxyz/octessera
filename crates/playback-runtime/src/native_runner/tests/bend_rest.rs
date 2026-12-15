//! The bend's resets and its copy to MIDI out: MIDI Active off, Panic, Bend Range changes.

use super::bend_strip::{bend_events, position, settle, strip_runner};

use super::*;
use realtime_engine::synth::{bend_position, BEND_MSB, MIRROR_BEND_MSB};
use std::time::Duration;

/// The runtime a MIDI Inst. slot's bend goes through: turning MIDI Active off puts the bend at
/// center on the wire before MIDI out goes quiet.
#[test]
fn midi_active_turning_off_sends_the_center_bend_to_a_midi_inst_slots_channel() {
    let mut runner = super::midi_note_in::keyboard_runner("keys");
    runner.instruments[0].kind = InstrumentType::Midi;
    runner.instruments[0].midi_enabled = true;
    runner.instruments[0].midi_channel = 3;
    runner.audio_io.usb_midi_out_enabled = true;
    runner.rebuild_menu();
    let mut runtime = crate::PlaybackRuntime::new(crate::RuntimeConfig {
        bpm: 120.0,
        sync_source: crate::SyncSource::Internal,
        midi_clock_out_enabled: false,
        midi_out_enabled: true,
        midi_out_internal_channels: 0,
        midi_echo_guard: false,
    });
    let mut host = crate::tests::support::FakeHost::default();
    let bend = crate::MidiControlChange::parse(&[0xE0, 0x7F, 0x7F]).unwrap();
    let mut messages = runner.send(bend.into()).unwrap();
    runner.append_runtime_config_if_changed(&mut messages);
    runtime.ingest_runner_messages(messages, &mut host).unwrap();
    assert!(host
        .midi_messages
        .iter()
        .any(|bytes| bytes == &[0xE2, 0x7F, 0x7F]));
    host.midi_messages.clear();

    assert!(runner.menu.set_bool_value_for_key("midiEnabled", false));
    runner.apply_or_schedule_menu_key("midiEnabled").unwrap();
    let mut messages = runner.messages_without_snapshot().unwrap();
    runner.append_runtime_config_if_changed(&mut messages);
    assert!(messages.iter().any(|message| matches!(
        message,
        RunnerMessage::RuntimeConfigChanged { config } if !config.midi_out_enabled
    )));
    runtime.ingest_runner_messages(messages, &mut host).unwrap();
    assert!(
        host.midi_messages
            .iter()
            .any(|bytes| bytes == &[0xE2, 0x00, 0x40]),
        "{:?}",
        host.midi_messages
    );
}

#[test]
fn a_bend_row_binding_on_an_aux_turn_marks_no_patch_dirty() {
    let mut runner = strip_runner();
    runner.instruments[0].bend_range = 12;
    assert!(runner.menu.focus_item_key("instruments.0.bend"));
    device_input(&mut runner, json!({ "type": "button_fn", "pressed": true }));
    device_input(
        &mut runner,
        json!({ "type": "encoder_press", "id": "aux1" }),
    );
    device_input(
        &mut runner,
        json!({ "type": "button_fn", "pressed": false }),
    );
    assert_eq!(
        runner.aux_bindings[0]
            .as_ref()
            .and_then(|binding| binding.turn_key.as_deref()),
        Some("instruments.0.bend")
    );
    let marks = runner.fast_autosave_marks;
    device_input(
        &mut runner,
        json!({ "type": "encoder_turn", "id": "aux1", "delta": 5 }),
    );
    settle(&mut runner, Duration::from_millis(300));
    assert_ne!(runner.instruments[0].bend_pct, 0, "the turn moved the row");
    assert_eq!(
        runner.fast_autosave_marks, marks,
        "a live knob marks no patch dirty"
    );
}

fn mirrored_msbs(messages: &[RunnerMessage]) -> Vec<u8> {
    messages
        .iter()
        .filter_map(|message| match message {
            RunnerMessage::MusicalEvents { events } => Some(events),
            _ => None,
        })
        .flatten()
        .filter_map(|event| match event {
            MusicalEvent::Cc {
                channel: 0,
                controller,
                value,
            } if *controller == MIRROR_BEND_MSB => Some(*value),
            _ => None,
        })
        .collect()
}

#[test]
fn bend_range_0_mirrors_no_bend_to_midi_out_and_the_mirror_follows_range_changes_with_the_wheel_held(
) {
    let wheel = crate::MidiControlChange::parse(&[0xE0, 0x7F, 0x7F]).unwrap();
    let mut runner = super::midi_note_in::keyboard_runner("keys");
    runner.instruments[0].bend_range = 12;
    let messages = runner.send(wheel.into()).unwrap();
    assert_eq!(mirrored_msbs(&messages).last(), Some(&127));

    for (range, mirrored) in [(0, 64), (12, 127), (0, 64)] {
        assert!(runner
            .menu
            .set_number_value_for_key("instruments.0.bendRange", range));
        runner
            .apply_or_schedule_menu_key("instruments.0.bendRange")
            .unwrap();
        let messages = runner.messages_without_snapshot().unwrap();
        assert_eq!(
            mirrored_msbs(&messages).last(),
            Some(&mirrored),
            "range {range}"
        );
    }
}

fn bent_runner_for_panic(kind: InstrumentType) -> NativeRunner {
    let mut runner = super::midi_note_in::keyboard_runner("keys");
    runner.instruments[0].kind = kind;
    runner.instruments[0].bend_range = 12;
    runner.instruments[0].midi_enabled = true;
    runner.instruments[0].midi_channel = 3;
    runner.rebuild_menu();
    runner.instruments[0].bend_pct = 50;
    runner.active_play_mode = ActivePlayMode::Page(PlayMode::Transpose);
    device_input(&mut runner, json!({ "type": "grid_press", "x": 7, "y": 7 }));
    settle(&mut runner, Duration::from_millis(300));
    runner.queue_slot_bends();
    runner.messages_without_snapshot().unwrap();
    runner
}

#[test]
fn panic_puts_the_bend_rows_and_the_strip_at_rest_for_internal_and_midi_inst_slots() {
    for kind in [InstrumentType::Synth, InstrumentType::Midi] {
        let mut runner = bent_runner_for_panic(kind);
        runner
            .execute_platform_action(crate::native_menu::PlatformAction::MidiPanic)
            .unwrap();
        let messages = runner.messages_without_snapshot().unwrap();
        assert_eq!(runner.instruments[0].bend_pct, 0, "{kind:?}");
        assert_eq!(runner.bend_strip_held(), None);
        assert_eq!(runner.menu.number_for_key("instruments.0.bend"), Some(0));
        let center = if kind == InstrumentType::Midi {
            messages.iter().any(|message| {
                matches!(message,
                RunnerMessage::MidiEvents { events } if events.contains(&MusicalEvent::Cc {
                    channel: 2, controller: BEND_MSB, value: 64 }))
            })
        } else {
            position(&bend_events(&messages)) == Some(8192)
        };
        assert!(center, "{kind:?}: {messages:?}");
    }
}

#[test]
fn panic_releases_a_cc_in_source_on_the_bend_row_so_an_lfo_swings_around_zero_again() {
    use super::tempo_lfo::lfo_on;
    let mut runner = bent_runner_for_panic(InstrumentType::Synth);
    runner.test_set_midi_enabled(true);
    super::in_place_menu_actions::press_key(&mut runner, "midiCc.0.target.instruments.0.bend");
    let change = crate::MidiControlChange::parse(&[0xB0, 1, 127]).unwrap();
    runner.send(change.into()).unwrap();
    assert_eq!(runner.instruments[0].bend_pct, 100);
    lfo_on(&mut runner, "instruments.0.bend", "1/8", 40);
    runner
        .execute_platform_action(crate::native_menu::PlatformAction::MidiPanic)
        .unwrap();
    assert_eq!(runner.menu.number_for_key("instruments.0.bend"), Some(0));
    super::midi_note_in::press_play(&mut runner);
    let mut positions = Vec::new();
    for _ in 0..48 {
        let messages = internal_pulses(&mut runner, 1);
        positions.extend(position(&bend_events(&messages)));
    }
    let (lowest, highest) = (
        positions.iter().min().copied().unwrap(),
        positions.iter().max().copied().unwrap(),
    );
    assert!(
        highest < bend_position(6.0) && lowest > bend_position(-6.0),
        "{lowest}..{highest}"
    );
    assert!(
        lowest < bend_position(0.0) && bend_position(0.0) < highest,
        "{lowest}..{highest}"
    );
}
