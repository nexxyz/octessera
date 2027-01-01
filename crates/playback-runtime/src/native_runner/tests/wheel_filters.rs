//! Where a filter that Link's lanes move goes when its instrument, its MIDI port, its lane or its wheel
//! goes, or another patch comes.

use super::midi_note_in::{press_play, send_note, MIDI_OUT_CHANNEL, MIDI_SLOT};
use super::wheels::{on_slot, on_wire, send, switch, wheels_runner};
use super::*;
use crate::native_runner::lane_sources::LaneKind;
use realtime_engine::synth::{BEND_MSB, FILTER_CUTOFF_CC, FORGET_FILTER_CC};

const CUTOFF_KEY: &str = "layers.0.link.modWheel.filterCutoff.enabled";

/// Layer 1's mod wheel up at 100 on its Filter Cutoff, its keys playing `slot`.
fn wheel_up_on(slot: usize) -> NativeRunner {
    let mut runner = wheels_runner();
    let link = &mut runner.layers[0].link;
    for event in [&mut link.activate, &mut link.stable, &mut link.deactivate] {
        event.slot = slot;
    }
    runner.rebuild_menu();
    runner.queue_slot_bends();
    let up = send(&mut runner, &[0xB0, 1, 100]);
    let heard = match slot {
        MIDI_SLOT => on_wire(&up, MIDI_OUT_CHANNEL, FILTER_CUTOFF_CC),
        _ => on_slot(&up, slot as u8, FILTER_CUTOFF_CC),
    };
    assert_eq!(heard, Some(100));
    runner
}

/// MIDI Out connects.
fn connect(runner: &mut NativeRunner) -> Vec<RunnerMessage> {
    let connected = HostMessage::RuntimeResult {
        result: crate::RuntimeStoreResult::MidiStatus {
            ok: true,
            message: None,
            selected_out_id: Some("out-2".into()),
            selected_in_id: None,
            port: Some(crate::protocol::MidiPortDirection::Out),
            answers_pick: true,
        },
    };
    runner.send(connected).unwrap()
}

fn pick(runner: &mut NativeRunner, key: &str, value: &str) -> Vec<RunnerMessage> {
    runner.catch_up_menu();
    assert!(runner.menu.set_enum_value_for_key(key, value), "{key}");
    runner.apply_or_schedule_menu_key(key).unwrap();
    runner.messages_without_snapshot().unwrap()
}

#[test]
fn a_midi_inst_moved_to_another_channel_takes_its_filter_along() {
    let mut runner = wheel_up_on(MIDI_SLOT);
    let key = format!("instruments.{MIDI_SLOT}.midi.channel");
    runner.catch_up_menu();
    assert!(runner.menu.set_number_value_for_key(&key, 12));
    runner.apply_or_schedule_menu_key(&key).unwrap();
    let moved = runner.messages_without_snapshot().unwrap();
    assert_eq!(
        on_wire(&moved, MIDI_OUT_CHANNEL, FILTER_CUTOFF_CC),
        Some(64),
        "{moved:?}"
    );
    assert_eq!(on_wire(&moved, 11, FILTER_CUTOFF_CC), Some(100));
}

#[test]
fn a_new_type_gives_the_filter_back_where_the_old_one_played() {
    let key = format!("instruments.{MIDI_SLOT}.type");
    let mut runner = wheel_up_on(MIDI_SLOT);
    let synth = pick(&mut runner, &key, "synth");
    let left = on_wire(&synth, MIDI_OUT_CHANNEL, FILTER_CUTOFF_CC);
    assert_eq!(left, Some(64), "{synth:?}");
    let now = on_slot(&synth, MIDI_SLOT as u8, FILTER_CUTOFF_CC);
    assert_eq!(now, Some(100));

    let mut runner = wheel_up_on(0);
    let gone = pick(&mut runner, "instruments.0.type", "none");
    assert!(on_slot(&gone, 0, FORGET_FILTER_CC).is_some(), "{gone:?}");
    assert_eq!(on_slot(&gone, 0, FILTER_CUTOFF_CC), None);
}

/// An Off slot keeps no filter for later: it gets none while the wheel turns, and the one the lane
/// plays then once it is an instrument again.
#[test]
fn an_off_slot_gets_the_filter_only_once_it_plays_again() {
    let mut runner = wheel_up_on(0);
    pick(&mut runner, "instruments.0.type", "none");
    let turned = send(&mut runner, &[0xB0, 1, 80]);
    assert_eq!(on_slot(&turned, 0, FILTER_CUTOFF_CC), None, "{turned:?}");
    let back = pick(&mut runner, "instruments.0.type", "synth");
    assert_eq!(on_slot(&back, 0, FILTER_CUTOFF_CC), Some(80));
}

/// The same for a lane the tiles move, and a patch load, which brings other lanes and instruments,
/// leaves nothing filtered either.
#[test]
fn a_tiles_filter_goes_back_too_when_its_instrument_moves_or_a_patch_loads() {
    for load in [false, true] {
        let mut runner = wheels_runner();
        let link = &mut runner.layers[0].link;
        for event in [&mut link.activate, &mut link.stable, &mut link.deactivate] {
            event.slot = MIDI_SLOT;
        }
        let plain = runner.config_payload();
        runner.layers[0]
            .link
            .lane_mut(ModulationAxis::X, LaneKind::FilterCutoff)
            .enabled = true;
        runner.refresh_layer_link(0);
        runner.rebuild_menu();
        runner.queue_slot_bends();
        let played = send_note(&mut runner, [0x90, 60, 100]);
        assert!(
            on_wire(&played, MIDI_OUT_CHANNEL, FILTER_CUTOFF_CC).is_some(),
            "{played:?}"
        );
        let left = if load {
            runner.apply_config_payload(plain).unwrap();
            runner.messages_without_snapshot().unwrap()
        } else {
            let key = format!("instruments.{MIDI_SLOT}.type");
            pick(&mut runner, &key, "synth")
        };
        assert_eq!(
            on_wire(&left, MIDI_OUT_CHANNEL, FILTER_CUTOFF_CC),
            Some(64),
            "load {load}: {left:?}"
        );
    }
}

/// Layer 2's wheel moved the filter layer 1's X lane had set for a held key; at rest it leaves the
/// filter to that lane again, and on one layer it leaves the average the same way.
#[test]
fn a_wheel_at_rest_leaves_a_held_note_to_the_lanes_still_on() {
    for wheel_layer in [0, 1] {
        let mut runner = wheels_runner();
        let x = runner.layers[0]
            .link
            .lane_mut(ModulationAxis::X, LaneKind::FilterCutoff);
        (x.enabled, x.from, x.to) = (true, 120, 120);
        for kind in [LaneKind::FilterCutoff, LaneKind::FilterResonance] {
            let lane = runner.layers[1]
                .link
                .lane_mut(ModulationAxis::ModWheel, kind);
            (lane.enabled, lane.from, lane.to) = (true, 0, 127);
        }
        let link = &mut runner.layers[1].link;
        for event in [&mut link.activate, &mut link.stable] {
            event.slot = 0;
        }
        runner.rebuild_menu();
        let held = send_note(&mut runner, [0x90, 60, 100]);
        assert_eq!(on_slot(&held, 0, FILTER_CUTOFF_CC), Some(120));
        let status = 0xB0 | wheel_layer;
        let up = send(&mut runner, &[status, 1, 20]);
        let wheel = [70, 20][usize::from(wheel_layer)];
        assert_eq!(on_slot(&up, 0, FILTER_CUTOFF_CC), Some(wheel));
        let rested = send(&mut runner, &[status, 121, 0]);
        assert_eq!(
            on_slot(&rested, 0, FILTER_CUTOFF_CC),
            Some(120),
            "{rested:?}"
        );
    }
}

/// A filter lane switched on under a wheel that is up is heard at once, and so are its From and To.
#[test]
fn a_filter_lane_edited_while_its_wheel_is_up_is_heard_at_once() {
    let mut runner = wheel_up_on(0);
    let off = switch(&mut runner, CUTOFF_KEY, false);
    assert!(on_slot(&off, 0, FORGET_FILTER_CC).is_some());
    let on = switch(&mut runner, CUTOFF_KEY, true);
    assert_eq!(on_slot(&on, 0, FILTER_CUTOFF_CC), Some(100));
    let key = "layers.0.link.modWheel.filterCutoff.to";
    runner.catch_up_menu();
    assert!(runner.menu.set_number_value_for_key(key, 0));
    runner.apply_or_schedule_menu_key(key).unwrap();
    let flat = runner.messages_without_snapshot().unwrap();
    assert_eq!(on_slot(&flat, 0, FILTER_CUTOFF_CC), Some(0));
}

/// The old gear gets its filter back before another MIDI Out is picked, and the new gear the one the
/// wheel still gives; the engine's own filter stays.
#[test]
fn picking_another_midi_out_leaves_no_filter_on_the_old_gear() {
    for slot in [0, MIDI_SLOT] {
        let channel = [0, MIDI_OUT_CHANNEL][usize::from(slot == MIDI_SLOT)];
        let mut runner = wheel_up_on(slot);
        runner.midi.send_instruments = MidiSendInstruments::All;
        let pick = crate::native_menu::PlatformAction::MidiOutput(Some("out-2".into()));
        runner.execute_platform_action(pick).unwrap();
        let left = runner.messages_without_snapshot().unwrap();
        assert_eq!(on_wire(&left, channel, FILTER_CUTOFF_CC), Some(64));
        assert_eq!(on_slot(&left, slot as u8, FILTER_CUTOFF_CC), None);
        assert_eq!(on_slot(&left, slot as u8, FORGET_FILTER_CC), None);
        let arrived = connect(&mut runner);
        assert_eq!(on_wire(&arrived, channel, FILTER_CUTOFF_CC), Some(100));
    }
}

/// With the X lane on too but no tile played yet, nothing holds a value once the wheel rests, so the
/// gear gets its filter back.
#[test]
fn a_wheel_at_rest_leaves_no_filter_to_a_lane_no_tile_has_played() {
    let mut runner = wheels_runner();
    let link = &mut runner.layers[0].link;
    for event in [&mut link.activate, &mut link.stable, &mut link.deactivate] {
        event.slot = MIDI_SLOT;
    }
    link.lane_mut(ModulationAxis::X, LaneKind::FilterCutoff)
        .enabled = true;
    runner.rebuild_menu();
    let up = send(&mut runner, &[0xB0, 1, 0]);
    assert_eq!(on_wire(&up, MIDI_OUT_CHANNEL, FILTER_CUTOFF_CC), Some(0));
    let panic = crate::native_menu::PlatformAction::MidiPanic;
    runner.execute_platform_action(panic).unwrap();
    let rested = runner.messages_without_snapshot().unwrap();
    assert_eq!(
        on_wire(&rested, MIDI_OUT_CHANNEL, FILTER_CUTOFF_CC),
        Some(64),
        "{rested:?}"
    );
}

/// An edited wheel lane is heard although another layer's tile lane moves the same instrument.
#[test]
fn an_edited_wheel_lane_is_heard_over_another_layers_tile_lane() {
    let mut runner = wheels_runner();
    let other = &mut runner.layers[1].link;
    for event in [&mut other.activate, &mut other.stable] {
        event.slot = 0;
    }
    let x = other.lane_mut(ModulationAxis::X, LaneKind::FilterCutoff);
    (x.enabled, x.from, x.to) = (true, 20, 20);
    runner.refresh_all_layer_links();
    runner.rebuild_menu();
    let played = send_note(&mut runner, [0x91, 60, 100]);
    assert_eq!(on_slot(&played, 0, FILTER_CUTOFF_CC), Some(20));
    let up = send(&mut runner, &[0xB0, 1, 127]);
    assert_eq!(on_slot(&up, 0, FILTER_CUTOFF_CC), Some(127));
    runner.catch_up_menu();
    let key = "layers.0.link.modWheel.filterCutoff.to";
    assert!(runner.menu.set_number_value_for_key(key, 81));
    runner.apply_or_schedule_menu_key(key).unwrap();
    let edited = runner.messages_without_snapshot().unwrap();
    assert_eq!(on_slot(&edited, 0, FILTER_CUTOFF_CC), Some(81));
}

/// Two MIDI Inst. on one channel: when one moves away, the channel goes to the filter of the other.
#[test]
fn a_channel_goes_to_the_filter_of_the_instrument_that_stays() {
    let mut runner = wheel_up_on(MIDI_SLOT);
    let stays = MIDI_SLOT + 1;
    runner.instruments[stays] = runner.instruments[MIDI_SLOT].clone();
    let other = &mut runner.layers[1].link;
    for event in [&mut other.activate, &mut other.stable] {
        event.slot = stays;
    }
    let x = other.lane_mut(ModulationAxis::X, LaneKind::FilterCutoff);
    (x.enabled, x.from, x.to) = (true, 20, 20);
    runner.refresh_all_layer_links();
    runner.rebuild_menu();
    let played = send_note(&mut runner, [0x91, 60, 100]);
    assert_eq!(
        on_wire(&played, MIDI_OUT_CHANNEL, FILTER_CUTOFF_CC),
        Some(20)
    );
    send(&mut runner, &[0xB0, 1, 104]);
    let moved = pick(
        &mut runner,
        &format!("instruments.{MIDI_SLOT}.type"),
        "synth",
    );
    assert_eq!(
        on_wire(&moved, MIDI_OUT_CHANNEL, FILTER_CUTOFF_CC),
        Some(20),
        "{moved:?}"
    );
}

/// The bend a wheel holds reaches the gear once MIDI Out connects, once: when the same port comes
/// back, and when a bend was queued between the pick and the answer.
#[test]
fn a_connected_midi_out_gets_the_held_bend_once() {
    for picked in [false, true] {
        let mut runner = wheel_up_on(MIDI_SLOT);
        send(&mut runner, &[0xE0, 127, 127]);
        if picked {
            let pick = crate::native_menu::PlatformAction::MidiOutput(Some("out-2".into()));
            runner.execute_platform_action(pick).unwrap();
            runner.queue_slot_bends();
            let left = runner.messages_without_snapshot().unwrap();
            assert_eq!(on_wire(&left, MIDI_OUT_CHANNEL, BEND_MSB), Some(64));
        }
        let arrived = connect(&mut runner);
        let events = arrived.iter().flat_map(|message| match message {
            RunnerMessage::MidiEvents { events } => events.clone(),
            _ => Vec::new(),
        });
        let bends = events.filter(|event| {
            matches!(
                event,
                MusicalEvent::Cc {
                    controller: BEND_MSB,
                    ..
                }
            )
        });
        assert_eq!(bends.count(), 1, "picked {picked}: {arrived:?}");
    }
}

/// `runner` playing layer 1's key of tile 1/1, its first hit sounded and its Retrig hits waiting.
fn with_hits_waiting(runner: &mut NativeRunner, heard: u8) {
    runner.layers[0].link.stamp_every_tile("0", 3);
    runner.refresh_all_layer_links();
    runner.rebuild_menu();
    press_play(runner);
    let mut played = send_note(runner, [0x90, 60, 100]);
    for _ in 0..48 {
        if on_slot(&played, 0, heard).is_some() {
            break;
        }
        played = internal_pulses(runner, 1);
    }
    assert!(on_slot(&played, 0, heard).is_some());
    assert!(!runner.delayed_link_events[0].is_empty());
}

/// Hits still waiting after a lane went off bring back neither its filter nor its bend.
#[test]
fn a_waiting_hit_lands_without_the_value_of_a_lane_switched_off() {
    for (lane, controller, rest) in [
        ("filterCutoff", FILTER_CUTOFF_CC, None),
        ("bend", BEND_MSB, Some(64)),
    ] {
        let mut runner = wheels_runner();
        for kind in [LaneKind::FilterCutoff, LaneKind::Bend] {
            let lane = runner.layers[0].link.lane_mut(ModulationAxis::X, kind);
            (lane.enabled, lane.from, lane.to) = (true, 120, 120);
        }
        with_hits_waiting(&mut runner, controller);
        let off = switch(
            &mut runner,
            &format!("layers.0.link.x.{lane}.enabled"),
            false,
        );
        assert_eq!(on_slot(&off, 0, controller), rest, "{lane}: {off:?}");
        let landed = internal_pulses(&mut runner, 24);
        assert_eq!(on_slot(&landed, 0, controller), None, "{lane}");
    }
}

/// A wheel's lane edited while hits wait gives them what it gives the slot at once.
#[test]
fn a_waiting_hit_lands_with_an_edited_wheel_lanes_new_value() {
    let mut runner = wheels_runner();
    send(&mut runner, &[0xB0, 1, 127]);
    with_hits_waiting(&mut runner, FILTER_CUTOFF_CC);
    let key = "layers.0.link.modWheel.filterCutoff.to";
    runner.catch_up_menu();
    assert!(runner.menu.set_number_value_for_key(key, 30));
    runner.apply_or_schedule_menu_key(key).unwrap();
    let mut heard = runner.messages_without_snapshot().unwrap();
    heard.extend(internal_pulses(&mut runner, 24));
    assert_eq!(on_slot(&heard, 0, FILTER_CUTOFF_CC), Some(30));
}

/// Two layers' wheels rest together: the channel a MIDI Inst. leaves goes to the filter Send MIDI's
/// copy of the other slot has once both are at rest.
#[test]
fn a_channel_left_as_wheels_rest_together_goes_to_the_filter_that_stays() {
    let mut runner = wheel_up_on(MIDI_SLOT);
    runner.instruments[MIDI_SLOT].midi_channel = 1;
    runner.midi.send_instruments = MidiSendInstruments::All;
    let other = &mut runner.layers[1].link;
    other
        .lane_mut(ModulationAxis::ModWheel, LaneKind::FilterCutoff)
        .enabled = true;
    let x = other.lane_mut(ModulationAxis::X, LaneKind::FilterCutoff);
    (x.enabled, x.from, x.to) = (true, 35, 35);
    for event in [
        &mut other.activate,
        &mut other.stable,
        &mut other.deactivate,
    ] {
        event.slot = 0;
    }
    runner.refresh_all_layer_links();
    runner.rebuild_menu();
    runner.queue_slot_bends();
    send_note(&mut runner, [0x91, 60, 100]);
    send(&mut runner, &[0xB1, 1, 10]);
    runner.rest_wheels(None);
    let rested = runner.messages_without_snapshot().unwrap();
    assert_eq!(
        on_slot(&rested, 0, FILTER_CUTOFF_CC),
        Some(35),
        "{rested:?}"
    );
    assert_eq!(
        on_wire(&rested, 0, FILTER_CUTOFF_CC),
        Some(35),
        "{rested:?}"
    );
}

/// A wheel that moves without moving the filter sends it no second time.
#[test]
fn a_wheel_that_leaves_the_filter_where_it_is_sends_nothing() {
    for slot in [0, MIDI_SLOT] {
        let mut runner = wheel_up_on(slot);
        let heard = |messages: &[RunnerMessage]| match slot {
            MIDI_SLOT => on_wire(messages, MIDI_OUT_CHANNEL, FILTER_CUTOFF_CC),
            _ => on_slot(messages, slot as u8, FILTER_CUTOFF_CC),
        };
        let again = send(&mut runner, &[0xB0, 1, 100]);
        assert_eq!(heard(&again), None, "slot {slot}: {again:?}");
        let moved = send(&mut runner, &[0xB0, 1, 101]);
        assert_eq!(heard(&moved), Some(101));
    }
}
