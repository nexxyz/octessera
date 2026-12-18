//! A Link Bend lane's tile bend is one input of its slot's bend: it holds until the slot's own
//! bend moves, and every change that moves the slot, rests the bends or replaces the slot takes
//! it back to center where it went.

use super::bend_destination::{midi_bends_on, midi_inst_runner};
use super::bend_rest::midi_center_on;
use super::*;

/// A MIDI Inst. on slot 0 whose layer's Y Bend lane bent its channel from the top row's tile.
fn lane_bent() -> NativeRunner {
    let mut runner = midi_inst_runner();
    runner.layers[0].link.y.bend.enabled = true;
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
    rig.runner.layers[0].link.y.bend.enabled = true;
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
        runner.layers[0].link.y.bend.enabled = true;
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
fn internal_lane_runner() -> NativeRunner {
    let mut runner = super::midi_note_in::keyboard_runner("keys");
    runner.instruments[0].kind = InstrumentType::Synth;
    runner.instruments[0].bend_range = 12;
    runner.layers[0].link.y.bend.enabled = true;
    runner.rebuild_menu();
    runner
}

/// Presses and lets go of the top row's tile, returning what the press sent.
fn tap(runner: &mut NativeRunner) -> Vec<RunnerMessage> {
    let pressed = device_input(runner, json!({ "type": "grid_press", "x": 2, "y": 7 }));
    device_input(runner, json!({ "type": "grid_release", "x": 2, "y": 7 }));
    runner.messages_without_snapshot().unwrap();
    pressed
}

/// The lane's bend holds until the slot's own bend moves: the same tile bends the engine no
/// further but sends its Send MIDI copy again, the strip takes over and springs back to center,
/// and a keyboard bend replaces it.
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
    let change = crate::MidiControlChange::parse(&[0xE0, 0, 0x60]).unwrap();
    let wheel = runner.send(change.into()).unwrap();
    assert_eq!(
        position(&bend_events_on(&wheel, 0)),
        Some(bend_position(6.0))
    );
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

/// Stops the transport by `path`: Shift+S, the host's Stop, or a MIDI Stop.
fn stop(runner: &mut NativeRunner, path: &str) -> Vec<RunnerMessage> {
    runner.midi.respond_to_start_stop = true;
    let mut messages = match path {
        "shift+s" => {
            let mut messages =
                device_input(runner, json!({ "type": "button_shift", "pressed": true }));
            messages.extend(device_input(
                runner,
                json!({ "type": "button_s", "pressed": true }),
            ));
            messages.extend(device_input(
                runner,
                json!({ "type": "button_shift", "pressed": false }),
            ));
            messages
        }
        "host" => runner.send(HostMessage::TransportStop).unwrap(),
        "midi stop" => runner.send(HostMessage::MidiRealtimeStop).unwrap(),
        other => unreachable!("{other}"),
    };
    messages.extend(runner.messages_without_snapshot().unwrap());
    assert_eq!(
        runner.transport.transport,
        RuntimeTransportState::Stopped,
        "{path}"
    );
    messages
}

const STOP_PATHS: [&str; 3] = ["shift+s", "host", "midi stop"];

fn no_midi_bend(messages: &[RunnerMessage]) -> bool {
    (0..16).all(|channel| midi_bends_on(messages, channel) == 0)
}

/// Stop, from every path, takes an internal slot's lane bend back to its own bend, on the engine
/// and on its Send MIDI copy, and nothing follows later; after Play the next tile bends again.
#[test]
fn stop_drops_an_internal_slots_lane_bend_and_the_next_tile_after_play_bends_again() {
    use super::bend_rest::mirrored_msbs;
    use super::bend_strip::{bend_events_on, position};
    use realtime_engine::synth::bend_position;
    for path in STOP_PATHS {
        let mut runner = internal_lane_runner();
        let lane = position(&bend_events_on(&tap(&mut runner), 0)).unwrap();
        assert_ne!(lane, bend_position(0.0));
        let stopped = stop(&mut runner, path);
        assert_eq!(
            position(&bend_events_on(&stopped, 0)),
            Some(bend_position(0.0)),
            "{path}: {stopped:?}"
        );
        assert_eq!(mirrored_msbs(&stopped), [64], "{path}: {stopped:?}");
        assert!(no_midi_bend(&stopped), "{path}: {stopped:?}");
        runner.queue_slot_bends();
        let later = runner.messages_without_snapshot().unwrap();
        assert!(bend_events_on(&later, 0).is_empty(), "{path}: {later:?}");
        assert!(mirrored_msbs(&later).is_empty(), "{path}: {later:?}");

        device_input(&mut runner, json!({ "type": "button_s", "pressed": true }));
        assert_eq!(runner.transport.transport, RuntimeTransportState::Playing);
        runner.messages_without_snapshot().unwrap();
        let again = tap(&mut runner);
        assert_eq!(
            position(&bend_events_on(&again, 0)),
            Some(lane),
            "{path}: {again:?}"
        );
        assert_eq!(mirrored_msbs(&again).len(), 1, "{path}: the copy follows");
    }
}

/// With the Bend row at 50, Stop takes the lane's bend back to the row's bend, not to center.
#[test]
fn stop_takes_an_internal_slots_lane_bend_back_to_its_bend_row() {
    use super::bend_rest::mirrored_msbs;
    use super::bend_strip::{bend_events_on, position};
    use realtime_engine::synth::bend_position;
    let mut runner = internal_lane_runner();
    runner.instruments[0].bend_pct = 50;
    runner.queue_slot_bends();
    let row = runner.messages_without_snapshot().unwrap();
    assert_eq!(position(&bend_events_on(&row, 0)), Some(bend_position(6.0)));
    let lane = position(&bend_events_on(&tap(&mut runner), 0)).unwrap();
    assert_ne!(lane, bend_position(6.0));
    let stopped = stop(&mut runner, "host");
    assert_eq!(
        position(&bend_events_on(&stopped, 0)),
        Some(bend_position(6.0)),
        "{stopped:?}"
    );
    assert_eq!(mirrored_msbs(&stopped), [96], "{stopped:?}");
}

/// Stop leaves a MIDI Inst. slot's lane bend on its channel: no bend goes out, then or later.
#[test]
fn stop_keeps_a_midi_inst_slots_lane_bend_and_sends_no_bend() {
    for path in STOP_PATHS {
        let mut runner = lane_bent();
        let stopped = stop(&mut runner, path);
        assert!(no_midi_bend(&stopped), "{path}: {stopped:?}");
        runner.queue_slot_bends();
        let later = runner.messages_without_snapshot().unwrap();
        assert!(no_midi_bend(&later), "{path}: {later:?}");
    }
}

/// An internal slot whose Send MIDI copy carries its lane bend: Send MIDI All on slot 0, Bend
/// Range 12, and the top row's tile bent the copy.
fn send_midi_lane_rig() -> super::midi_drum::Rig {
    let mut rig = super::midi_drum::Rig::new("synth");
    rig.runner.instruments[0].bend_range = 12;
    rig.runner.midi.respond_to_start_stop = true;
    rig.runner.layers[0].link.y.bend.enabled = true;
    rig.runner.rebuild_menu();
    rig.turn("midi.sendInstruments", 1);
    rig.press(2, 7);
    let sent = std::mem::take(&mut rig.host.midi_messages);
    let bend = sent.iter().rev().find(|bytes| is_bend(bytes));
    assert!(
        bend.is_some_and(|bytes| bytes[..] != MIDI_CENTER),
        "the copy bends: {sent:?}"
    );
    rig
}

const MIDI_CENTER: [u8; 3] = [0xE0, 0, 64];

fn is_bend(bytes: &[u8]) -> bool {
    bytes.first().is_some_and(|status| status & 0xF0 == 0xE0)
}

/// Stop, from every path, sends an internal slot's Send MIDI copy its own bend, center here.
#[test]
fn stop_sends_an_internal_slots_send_midi_copy_its_own_bend() {
    for stop in [
        HostMessage::TransportStop,
        HostMessage::MidiRealtimeStop,
        HostMessage::DeviceInput {
            input: json!({ "type": "button_fn", "pressed": true }),
            request_snapshot: None,
        },
    ] {
        let mut rig = send_midi_lane_rig();
        let fn_stop = matches!(stop, HostMessage::DeviceInput { .. });
        rig.runtime
            .dispatch_host_message(stop, &mut rig.runner, &mut rig.host)
            .unwrap();
        if fn_stop {
            for input in [
                json!({ "type": "button_s", "pressed": true }),
                json!({ "type": "button_fn", "pressed": false }),
            ] {
                let message = HostMessage::DeviceInput {
                    input,
                    request_snapshot: None,
                };
                rig.runtime
                    .dispatch_host_message(message, &mut rig.runner, &mut rig.host)
                    .unwrap();
            }
        }
        assert_eq!(
            rig.runner.transport.transport,
            RuntimeTransportState::Stopped
        );
        let stopped = std::mem::take(&mut rig.host.midi_messages);
        let bends: Vec<_> = stopped.iter().filter(|bytes| is_bend(bytes)).collect();
        assert_eq!(bends, [&MIDI_CENTER.to_vec()], "{stopped:?}");
    }
}

/// After Stop, a Type change to MIDI Drum or Bend Range 0 leaves the Send MIDI copy at center.
#[test]
fn after_stop_a_type_or_bend_range_change_leaves_the_send_midi_copy_at_center() {
    for (key, detents) in [("instruments.0.type", 6), ("instruments.0.bendRange", -12)] {
        let mut rig = send_midi_lane_rig();
        rig.runtime
            .dispatch_host_message(HostMessage::TransportStop, &mut rig.runner, &mut rig.host)
            .unwrap();
        rig.turn(key, detents);
        let slot = &rig.runner.instruments[0];
        assert!(
            slot.kind == InstrumentType::MidiDrum || slot.bend_range == 0,
            "{key}"
        );
        let after = std::mem::take(&mut rig.host.midi_messages);
        let last = after.iter().rev().find(|bytes| is_bend(bytes));
        assert_eq!(
            last.map(Vec::as_slice),
            Some(&MIDI_CENTER[..]),
            "{key}: {after:?}"
        );
    }
}
