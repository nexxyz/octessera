//! A bent slot whose bend goes somewhere else (a type or channel change, MIDI out off, a patch
//! load) leaves no gear bent where it was, and its new place gets the bend it should have.

use super::bend_rest::{midi_center_on, mirrored_msbs};
use super::*;
use realtime_engine::synth::BEND_MSB;
use std::time::{Duration, Instant};

/// Moves slot 0's Bend row to `pct` at `at` and lets a MIDI Inst.'s ramp finish.
fn bend_row_to(runner: &mut NativeRunner, pct: i16, at: Instant) -> Vec<RunnerMessage> {
    runner.instruments[0].bend_pct = pct;
    runner.queue_slot_bends_at(at);
    runner.advance_bend_strip_at(at + Duration::from_millis(100));
    runner.messages_without_snapshot().unwrap()
}

fn midi_inst_runner() -> NativeRunner {
    let mut runner = super::midi_note_in::keyboard_runner("keys");
    runner.instruments[0].kind = InstrumentType::Midi;
    runner.instruments[0].midi_enabled = true;
    runner.instruments[0].midi_channel = 3;
    runner.rebuild_menu();
    runner
}

fn midi_bends_on(messages: &[RunnerMessage], channel: u8) -> usize {
    messages
        .iter()
        .filter_map(|message| match message {
            RunnerMessage::MidiEvents { events } => Some(events),
            _ => None,
        })
        .flatten()
        .filter(|event| {
            matches!(event, MusicalEvent::Cc { channel: at, controller: BEND_MSB, .. } if *at == channel)
        })
        .count()
}

#[test]
fn a_type_change_to_midi_drum_or_off_puts_the_send_midi_copy_of_a_bent_slot_at_center() {
    for kind in ["midi_drum", "none"] {
        let mut runner = super::midi_note_in::keyboard_runner("keys");
        runner.instruments[0].bend_range = 12;
        let bent = bend_row_to(&mut runner, 50, Instant::now());
        assert_ne!(mirrored_msbs(&bent).last(), Some(&64), "the copy is bent");

        super::tempo_modulation::set_menu_enum(&mut runner, "instruments.0.type", kind);
        let messages = runner.messages_without_snapshot().unwrap();
        assert_eq!(mirrored_msbs(&messages).last(), Some(&64), "{kind}");
    }
}

/// A MIDI Inst. slot's Bend row moved while MIDI Active is off reaches its channel once MIDI is
/// on again, as a Send MIDI copy's bend does.
#[test]
fn a_bend_moved_while_midi_is_off_reaches_a_midi_inst_slots_channel_once_midi_is_on() {
    let mut runner = midi_inst_runner();
    runner.audio_io.usb_midi_out_enabled = true;
    let mut runtime = crate::PlaybackRuntime::new(crate::RuntimeConfig {
        bpm: 120.0,
        sync_source: crate::SyncSource::Internal,
        midi_clock_out_enabled: false,
        midi_out_enabled: true,
        midi_out_internal_channels: 0,
        midi_echo_guard: false,
    });
    let mut host = crate::tests::support::FakeHost::default();
    let mut pass = |runner: &mut NativeRunner, mut messages: Vec<RunnerMessage>| {
        messages.extend(runner.messages_without_snapshot().unwrap());
        runner.append_runtime_config_if_changed(&mut messages);
        runtime.ingest_runner_messages(messages, &mut host).unwrap();
        std::mem::take(&mut host.midi_messages)
    };
    pass(&mut runner, Vec::new());
    runner.test_set_midi_enabled(false);
    pass(&mut runner, Vec::new());
    let moved = bend_row_to(&mut runner, 100, Instant::now());
    assert!(pass(&mut runner, moved).is_empty(), "MIDI out is off");
    runner.test_set_midi_enabled(true);
    let sent = pass(&mut runner, Vec::new());
    assert_eq!(
        sent.iter().rfind(|bytes| bytes[0] == 0xE2),
        Some(&vec![0xE2, 0x7F, 0x7F]),
        "{sent:?}"
    );
}

/// A load that moves a bent MIDI Inst. slot to another channel or makes it a Synth leaves its old
/// channel at center.
#[test]
fn a_load_moving_a_bent_midi_inst_slot_centers_its_old_channel() {
    for change in ["channel", "type"] {
        let mut runner = midi_inst_runner();
        let bent = bend_row_to(&mut runner, 100, Instant::now());
        assert!(midi_bends_on(&bent, 2) > 0 && !midi_center_on(&bent, 2));
        let mut payload = runner.config_payload();
        let slot = &mut payload["runtimeConfig"]["instruments"][0];
        if change == "channel" {
            slot["midi"]["channel"] = json!(5);
        } else {
            slot["type"] = json!("synth");
        }
        runner.apply_config_payload(payload).unwrap();
        let loaded = runner.messages_without_snapshot().unwrap();
        assert!(midi_center_on(&loaded, 2), "{change}: {loaded:?}");
    }
}

/// A load that makes a slot with a bent Send MIDI copy a MIDI Inst. leaves the copy at center.
#[test]
fn a_load_making_a_bent_synth_a_midi_inst_centers_its_send_midi_copy() {
    let mut runner = super::midi_note_in::keyboard_runner("keys");
    runner.instruments[0].bend_range = 12;
    let bent = bend_row_to(&mut runner, 50, Instant::now());
    assert_ne!(mirrored_msbs(&bent).last(), Some(&64));
    let mut payload = runner.config_payload();
    let slot = &mut payload["runtimeConfig"]["instruments"][0];
    slot["type"] = json!("midi");
    slot["midi"]["enabled"] = json!(true);
    slot["midi"]["channel"] = json!(5);
    runner.apply_config_payload(payload).unwrap();
    let loaded = runner.messages_without_snapshot().unwrap();
    assert_eq!(mirrored_msbs(&loaded).last(), Some(&64), "{loaded:?}");
}

/// Panic and a load send no bend for an Off or MIDI Drum slot that stayed put: neither can
/// bend, so their channels and Send MIDI copies hear nothing.
#[test]
fn panic_and_a_load_send_no_bend_for_off_or_midi_drum_slots() {
    let mut runner = super::midi_note_in::keyboard_runner("keys");
    for slot in 0..INSTRUMENT_COUNT {
        runner.instruments[slot].kind = InstrumentType::None;
    }
    runner.instruments[0].kind = InstrumentType::MidiDrum;
    runner.instruments[0].midi_drum.settings.enabled = true;
    runner.rebuild_menu();
    runner.queue_slot_bends();
    runner.messages_without_snapshot().unwrap();
    runner
        .execute_platform_action(crate::native_menu::PlatformAction::MidiPanic)
        .unwrap();
    let panic = runner.messages_without_snapshot().unwrap();
    let payload = runner.config_payload();
    runner.apply_config_payload(payload).unwrap();
    let load = runner.messages_without_snapshot().unwrap();
    for messages in [panic, load] {
        let bends = messages
            .iter()
            .filter_map(|message| match message {
                RunnerMessage::MidiEvents { events } | RunnerMessage::MusicalEvents { events } => {
                    Some(events)
                }
                _ => None,
            })
            .flatten()
            .filter(|event| {
                matches!(
                    event,
                    MusicalEvent::Cc {
                        controller: 128..=134,
                        ..
                    }
                )
            })
            .count();
        assert_eq!(bends, 0, "{messages:?}");
    }
}

/// A MIDI Inst. on slot 0 whose layer's Y Bend lane bent its channel from the top row's tile.
fn lane_bent() -> NativeRunner {
    let mut runner = midi_inst_runner();
    runner.layers[0].link.y.bend.enabled = true;
    runner.rebuild_menu();
    runner.queue_slot_bends();
    let press = device_input(&mut runner, json!({ "type": "grid_press", "x": 2, "y": 7 }));
    device_input(
        &mut runner,
        json!({ "type": "grid_release", "x": 2, "y": 7 }),
    );
    assert!(midi_bends_on(&press, 2) > 0 && !midi_center_on(&press, 2));
    runner.messages_without_snapshot().unwrap();
    runner
}

/// A load that moves a slot a Bend lane bent leaves its old channel at center.
#[test]
fn a_load_moving_a_lane_bent_midi_inst_slot_centers_its_old_channel() {
    for change in ["channel", "type"] {
        let mut runner = lane_bent();
        let mut payload = runner.config_payload();
        let slot = &mut payload["runtimeConfig"]["instruments"][0];
        if change == "channel" {
            slot["midi"]["channel"] = json!(5);
        } else {
            slot["type"] = json!("synth");
        }
        runner.apply_config_payload(payload).unwrap();
        let loaded = runner.messages_without_snapshot().unwrap();
        assert!(midi_center_on(&loaded, 2), "{change}: {loaded:?}");
    }
}

/// Panic rests a lane's bend on a slot its layer no longer plays.
#[test]
fn panic_centers_a_lane_bend_on_a_slot_the_layer_left() {
    let mut runner = lane_bent();
    runner.edit_menu_key("layers.0.link.liveInst", 1).unwrap();
    runner.messages_without_snapshot().unwrap();
    assert_ne!(runner.layers[0].link.live_slot, 0);
    runner
        .execute_platform_action(crate::native_menu::PlatformAction::MidiPanic)
        .unwrap();
    let panic = runner.messages_without_snapshot().unwrap();
    assert!(midi_center_on(&panic, 2), "{panic:?}");
}

/// Reset and a factory preset on a slot a Bend lane bent leave its channel at center.
#[test]
fn reset_or_a_factory_preset_centers_a_lane_bent_midi_inst_channel() {
    for reset in [true, false] {
        let mut runner = lane_bent();
        let mut messages = if reset {
            runner
                .execute_menu_action(NativeMenuAction::ResetInstrument { index: 0 })
                .unwrap();
            confirm_current_dialog(&mut runner)
        } else {
            runner
                .execute_confirmed_action(NativeMenuAction::PlatformEffect(
                    crate::native_menu::PlatformAction::FactoryInstrumentLoad {
                        kind: crate::native_menu::FactoryLoadKind::SynthPreset,
                        slot: 0,
                        id: "organ".into(),
                    },
                ))
                .unwrap();
            Vec::new()
        };
        messages.extend(runner.messages_without_snapshot().unwrap());
        assert!(midi_center_on(&messages, 2), "reset {reset}: {messages:?}");
    }
}
