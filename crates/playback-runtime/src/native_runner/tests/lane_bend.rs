//! A Link Bend lane's tile bend is one input of its slot's bend: it holds until the slot's own
//! bend moves, and every change that moves the slot, rests the bends or replaces the slot takes
//! it back to center where it went.

use super::bend_destination::{midi_bends_on, midi_inst_runner};
use super::bend_rest::midi_center_on;
use super::*;

/// A MIDI Inst. on slot 0 whose layer's Y Bend lane bent its channel from the top row's tile.
pub(super) fn lane_bent() -> NativeRunner {
    let mut runner = midi_inst_runner();
    runner.layers[0]
        .link
        .lane_mut(ModulationAxis::Y, LaneKind::Bend)
        .enabled = true;
    runner.rebuild_menu();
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

/// Panic rests a lane's bend on a slot Tile On left and only Stays On still plays.
#[test]
fn panic_centers_a_lane_bend_on_a_slot_tile_on_left() {
    let mut runner = lane_bent();
    runner.layers[0].link.stable.action = TriggerAction::NoteOn;
    runner
        .edit_menu_key("layers.0.link.mapping.activate.slot", 1)
        .unwrap();
    runner.messages_without_snapshot().unwrap();
    assert_ne!(runner.layers[0].link.activate.slot, 0);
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

/// A menu edit of the slot's MIDI Channel, Type or MIDI Inst. toggle leaves the channel a Bend
/// lane bent at center.
#[test]
fn a_menu_edit_moving_a_lane_bent_midi_inst_slot_centers_its_old_channel() {
    for key in [
        "instruments.0.midi.channel",
        "instruments.0.type",
        "instruments.0.midi.enabled",
    ] {
        let mut runner = lane_bent();
        let place = |runner: &NativeRunner| {
            let slot = &runner.instruments[0];
            (slot.kind, slot.midi_enabled, slot.midi_channel)
        };
        let before = place(&runner);
        runner.edit_menu_key(key, 1).unwrap();
        if place(&runner) == before {
            runner.edit_menu_key(key, -1).unwrap();
        }
        assert_ne!(place(&runner), before, "{key}");
        let messages = runner.messages_without_snapshot().unwrap();
        assert!(midi_center_on(&messages, 2), "{key}: {messages:?}");
    }
}

/// A MIDI Drum never bends, so its layer's Bend lane sends nothing to its channel.
#[test]
fn a_bend_lane_sends_no_bend_to_a_midi_drum() {
    let mut rig = super::midi_drum::Rig::midi_drum();
    rig.runner.layers[0]
        .link
        .lane_mut(ModulationAxis::Y, LaneKind::Bend)
        .enabled = true;
    rig.runner.rebuild_menu();
    rig.assign(2, -10);
    rig.press(2, 7);
    rig.back();
    rig.host.midi_messages.clear();
    rig.hold(2, 7);
    let sent = std::mem::take(&mut rig.host.midi_messages);
    assert!(
        sent.iter().any(|bytes| bytes[0] & 0xF0 == 0x90),
        "the drum plays: {sent:?}"
    );
    assert!(
        !sent.iter().any(|bytes| bytes[0] & 0xF0 == 0xE0),
        "{sent:?}"
    );
}

/// An internal slot's lane bend follows its Bend Range, and Send MIDI copies its share; at Bend
/// Range 0 the engine does not bend and the copy says center.
#[test]
fn an_internal_slots_lane_bend_follows_its_bend_range_and_its_send_midi_copy() {
    use realtime_engine::synth::{bend_position, MIRROR_BEND_LSB, MIRROR_BEND_MSB};
    for range in [12, 0] {
        let mut runner = super::midi_note_in::keyboard_runner("keys");
        runner.instruments[0].kind = InstrumentType::Synth;
        runner.instruments[0].bend_range = range;
        runner.layers[0]
            .link
            .lane_mut(ModulationAxis::Y, LaneKind::Bend)
            .enabled = true;
        runner.rebuild_menu();
        let press = device_input(&mut runner, json!({ "type": "grid_press", "x": 2, "y": 7 }));
        let audio: Vec<_> = press
            .iter()
            .filter_map(|message| match message {
                RunnerMessage::MusicalEvents { events } => Some(events),
                _ => None,
            })
            .flatten()
            .collect();
        let pair = |msb: u8, lsb: u8| {
            let value = |wanted: u8| {
                audio.iter().rev().find_map(|event| match event {
                    MusicalEvent::Cc {
                        channel: 0,
                        controller,
                        value,
                    } if *controller == wanted => Some(u16::from(*value)),
                    _ => None,
                })
            };
            value(msb).zip(value(lsb)).map(|(msb, lsb)| msb << 7 | lsb)
        };
        let copied = pair(MIRROR_BEND_MSB, MIRROR_BEND_LSB);
        if range == 0 {
            assert_eq!(
                (pair(128, 129), copied),
                (None, None),
                "nothing bends and no copy goes out"
            );
            continue;
        }
        let share = copied.unwrap();
        assert_ne!(share, 8192, "the lane bends");
        let fraction = (f32::from(share) - 8192.0) / 8192.0;
        assert_eq!(pair(128, 129), Some(bend_position(fraction * 12.0)));
    }
}

/// A Synth on slot 0, Bend Range 12, whose layer's Y Bend lane is on.
pub(super) fn internal_lane_runner() -> NativeRunner {
    let mut runner = super::midi_note_in::keyboard_runner("keys");
    runner.instruments[0].kind = InstrumentType::Synth;
    runner.instruments[0].bend_range = 12;
    runner.layers[0]
        .link
        .lane_mut(ModulationAxis::Y, LaneKind::Bend)
        .enabled = true;
    runner.rebuild_menu();
    runner
}

/// Presses and lets go of the top row's tile, returning what the press sent.
pub(super) fn tap(runner: &mut NativeRunner) -> Vec<RunnerMessage> {
    let pressed = device_input(runner, json!({ "type": "grid_press", "x": 2, "y": 7 }));
    device_input(runner, json!({ "type": "grid_release", "x": 2, "y": 7 }));
    runner.messages_without_snapshot().unwrap();
    pressed
}

/// The lane's bend holds until the slot's own bend moves: the same tile bends the engine no
/// further but sends its Send MIDI copy again, the strip takes over and springs back to center,
/// and a pitch wheel's bend adds to it.
#[test]
fn a_lane_bend_holds_until_the_slots_own_bend_moves() {
    use super::bend_rest::mirrored_msbs;
    use super::bend_strip::{bend_events_on, position};
    use realtime_engine::synth::bend_position;
    use std::time::{Duration, Instant};
    let mut runner = internal_lane_runner();
    let lane = position(&bend_events_on(&tap(&mut runner), 0)).unwrap();
    assert_ne!(lane, bend_position(0.0));
    let again = tap(&mut runner);
    assert!(bend_events_on(&again, 0).is_empty(), "{again:?}");
    assert_eq!(mirrored_msbs(&again).len(), 1, "the copy goes out again");

    let at = Instant::now();
    runner.press_bend_strip(7, at);
    runner.advance_bends_at(at + Duration::from_secs(1));
    let held = runner.messages_without_snapshot().unwrap();
    assert_eq!(
        position(&bend_events_on(&held, 0)),
        Some(bend_position(12.0 * 8191.0 / 8192.0))
    );
    runner.release_bend_strip(7, at + Duration::from_secs(1));
    runner.advance_bends_at(at + Duration::from_secs(3));
    let back = runner.messages_without_snapshot().unwrap();
    assert_eq!(
        position(&bend_events_on(&back, 0)),
        Some(bend_position(0.0))
    );

    assert_eq!(position(&bend_events_on(&tap(&mut runner), 0)), Some(lane));
    let wheel = |msb| crate::MidiControlChange::parse(&[0xE0, 0, msb]).unwrap();
    let both = runner.send(wheel(0x50).into()).unwrap();
    let both = position(&bend_events_on(&both, 0)).unwrap();
    let quarter = bend_position(3.0) - bend_position(0.0);
    assert_eq!(both - lane, quarter, "a quarter of the range on top");
    let rests = runner.send(wheel(0x40).into()).unwrap();
    assert_eq!(position(&bend_events_on(&rests, 0)), Some(lane));
}

/// A Type change, even to another internal type, and a factory preset of the same type drop the
/// lane's bend, so the slot's engine bend goes back to center.
#[test]
fn a_type_change_or_a_same_type_preset_drops_a_lane_bend() {
    use super::bend_strip::{bend_events_on, position};
    use realtime_engine::synth::bend_position;
    for preset in [false, true] {
        let mut runner = internal_lane_runner();
        tap(&mut runner);
        if preset {
            runner
                .execute_confirmed_action(NativeMenuAction::PlatformEffect(
                    crate::native_menu::PlatformAction::FactoryInstrumentLoad {
                        kind: crate::native_menu::FactoryLoadKind::SynthPreset,
                        slot: 0,
                        id: "organ".into(),
                    },
                ))
                .unwrap();
        } else {
            runner.edit_menu_key("instruments.0.type", 1).unwrap();
            assert_ne!(runner.instruments[0].kind, InstrumentType::Synth);
        }
        let messages = runner.messages_without_snapshot().unwrap();
        assert_eq!(
            position(&bend_events_on(&messages, 0)),
            Some(bend_position(0.0)),
            "preset {preset}: {messages:?}"
        );
    }
}
