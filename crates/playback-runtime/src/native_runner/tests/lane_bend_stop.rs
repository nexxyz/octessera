//! Stop takes an internal slot's Link Bend lane bend back to the slot's own bend, on its engine
//! slot and on its Send MIDI copy, and leaves a MIDI Inst.'s lane bend on its channel.

use super::bend_destination::midi_bends_on;
use super::lane_bend::{internal_lane_runner, lane_bent, tap};
use super::*;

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
/// Range 12, the Bend row at `bend_pct`, and the top row's tile bent the copy.
fn send_midi_lane_rig(bend_pct: i16) -> super::midi_drum::Rig {
    let mut rig = super::midi_drum::Rig::new("synth");
    rig.runner.instruments[0].bend_range = 12;
    rig.runner.instruments[0].bend_pct = bend_pct;
    rig.runner.midi.respond_to_start_stop = true;
    rig.runner.layers[0].link.y.bend.enabled = true;
    rig.runner.rebuild_menu();
    rig.turn("midi.sendInstruments", 1);
    rig.press(2, 7);
    let sent = std::mem::take(&mut rig.host.midi_messages);
    let bend = sent.iter().rev().find(|bytes| is_bend(bytes));
    assert!(
        bend.is_some_and(|bytes| bytes[..] != MIDI_CENTER && bytes[..] != ROW_BEND),
        "the copy bends: {sent:?}"
    );
    rig
}

const MIDI_CENTER: [u8; 3] = [0xE0, 0, 64];
/// The Bend row at 50 on MIDI channel 1.
const ROW_BEND: [u8; 3] = [0xE0, 0, 96];

fn is_bend(bytes: &[u8]) -> bool {
    bytes.first().is_some_and(|status| status & 0xF0 == 0xE0)
}

fn take_bends(rig: &mut super::midi_drum::Rig) -> Vec<Vec<u8>> {
    std::mem::take(&mut rig.host.midi_messages)
        .into_iter()
        .filter(|bytes| is_bend(bytes))
        .collect()
}

fn host_stop(rig: &mut super::midi_drum::Rig) {
    rig.runtime
        .dispatch_host_message(HostMessage::TransportStop, &mut rig.runner, &mut rig.host)
        .unwrap();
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
        let mut rig = send_midi_lane_rig(0);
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
        assert_eq!(take_bends(&mut rig), [MIDI_CENTER.to_vec()]);
    }
}

/// With the Bend row at 50, Stop sends the Send MIDI copy the row's bend, and a Type change to
/// MIDI Drum or Bend Range 0 afterwards takes the copy to center itself.
#[test]
fn after_stop_a_type_or_bend_range_change_takes_the_send_midi_copy_from_its_row_to_center() {
    for (key, detents) in [("instruments.0.type", 6), ("instruments.0.bendRange", -12)] {
        let mut rig = send_midi_lane_rig(50);
        host_stop(&mut rig);
        assert_eq!(take_bends(&mut rig), [ROW_BEND.to_vec()], "{key}");
        rig.turn(key, detents);
        let slot = &rig.runner.instruments[0];
        if key == "instruments.0.type" {
            assert_eq!(slot.kind, InstrumentType::MidiDrum);
        } else {
            assert_eq!(slot.bend_range, 0);
        }
        assert_eq!(take_bends(&mut rig), [MIDI_CENTER.to_vec()], "{key}");
    }
}

/// After Stop, Send MIDI switched off and on again brings the copy back to the row's bend, not to
/// the lane's bend Stop dropped.
#[test]
fn after_stop_send_midi_switched_back_on_sends_the_rows_bend() {
    let mut rig = send_midi_lane_rig(50);
    host_stop(&mut rig);
    assert_eq!(take_bends(&mut rig), [ROW_BEND.to_vec()]);
    rig.turn("midi.sendInstruments", -1);
    assert_eq!(take_bends(&mut rig), [MIDI_CENTER.to_vec()]);
    rig.turn("midi.sendInstruments", 1);
    assert_eq!(take_bends(&mut rig), [ROW_BEND.to_vec()]);
}
