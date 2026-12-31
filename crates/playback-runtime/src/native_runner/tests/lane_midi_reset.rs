//! A Filter lane giving MIDI gear its CC back at 64 when it switches off or its layer leaves:
//! once per MIDI channel, or at the value another lane still plays there.

use super::bound_behavior_actions::select_layer;
use super::midi_note_in::audio;
use super::*;
use crate::native_runner::lane_sources::LaneKind;
use crate::native_runner::midi_drum::NativeMidiDrumPad;
use crate::native_runner::modulation::tile_routing::lane_average;

const CHANNEL: u8 = 9;

/// Slot 0 is a MIDI Drum and slot 1 a MIDI Inst., both on MIDI channel 10; layer 0 plays slot 0
/// and layer 1 slot 1, neither with a lane on.
fn shared_channel_runner() -> NativeRunner {
    let mut runner = NativeRunner::new(NativeRunnerConfig {
        behavior_id: "keys".into(),
        ..NativeRunnerConfig::default()
    })
    .unwrap();
    runner.test_set_midi_enabled(true);
    let drum = &mut runner.instruments[0];
    drum.kind = InstrumentType::MidiDrum;
    drum.midi_drum.settings.enabled = true;
    drum.midi_drum.settings.channel = CHANNEL + 1;
    drum.midi_drum.assignments = vec![NativeMidiDrumPad {
        pad: Pad::of_tile(2, 3),
        note: 38,
        velocity: 90,
    }];
    let inst = &mut runner.instruments[1];
    inst.kind = InstrumentType::Midi;
    inst.midi_enabled = true;
    inst.midi_channel = CHANNEL + 1;
    for (layer, slot) in [(0, 0), (1, 1)] {
        play_on(&mut runner.layers[layer].link, slot);
    }
    runner
}

fn play_on(link: &mut NativeLinkLayer, slot: usize) {
    link.activate.slot = slot;
    link.stable.slot = slot;
    link.deactivate.slot = slot;
}

fn set_filter_lane(link: &mut NativeLinkLayer, controller: u8, enabled: bool) {
    match controller {
        74 => {
            link.lane_mut(ModulationAxis::X, LaneKind::FilterCutoff)
                .enabled = enabled
        }
        _ => {
            link.lane_mut(ModulationAxis::X, LaneKind::FilterResonance)
                .enabled = enabled
        }
    }
}

/// Layer `layer` plays and lets go of a tile in column `x`; what its X lanes, 0 to 127, then give.
fn tap(runner: &mut NativeRunner, layer: usize, x: usize) -> u8 {
    select_layer(runner, layer);
    for kind in ["grid_press", "grid_release"] {
        device_input(runner, json!({ "type": kind, "x": x, "y": 3 }));
    }
    select_layer(runner, 0);
    runner.messages_without_snapshot().unwrap();
    runner.catch_up_menu();
    let link = &runner.layers[layer].link;
    let tile = runner.layers[layer].played_tile;
    let kind = if link.lane(ModulationAxis::X, LaneKind::FilterCutoff).enabled {
        LaneKind::FilterCutoff
    } else {
        LaneKind::FilterResonance
    };
    lane_average(tile, runner.layers[layer].lanes(), kind).unwrap()
}

/// Layer 0, whose Tile Off Inst is slot 1, plays a tile there and then one on slot 0; what the first
/// gave.
fn tap_on_both(runner: &mut NativeRunner) -> u8 {
    let key = "layers.0.link.mapping.activate.slot";
    runner.edit_menu_key(key, 1).unwrap();
    let first = tap(runner, 0, 6);
    runner.edit_menu_key(key, -1).unwrap();
    assert_eq!(runner.layers[0].link.activate.slot, 0);
    assert_ne!(tap(runner, 0, 2), first);
    first
}

fn switch_off(runner: &mut NativeRunner, controller: u8) -> Vec<RunnerMessage> {
    let lane = if controller == 74 {
        "filterCutoff"
    } else {
        "filterResonance"
    };
    let key = format!("layers.0.link.x.{lane}.enabled");
    assert!(runner.menu.set_bool_value_for_key(&key, false));
    runner.apply_or_schedule_menu_key(&key).unwrap();
    runner.messages_without_snapshot().unwrap()
}

fn midi_filter_ccs(messages: &[RunnerMessage]) -> Vec<(u8, u8, u8)> {
    messages
        .iter()
        .filter_map(|message| match message {
            RunnerMessage::MidiEvents { events } => Some(events.clone()),
            _ => None,
        })
        .flatten()
        .filter_map(|event| match event {
            MusicalEvent::Cc {
                channel,
                controller: controller @ (71 | 74),
                value,
            } => Some((channel, controller, value)),
            _ => None,
        })
        .collect()
}

/// A MIDI Drum's Cutoff or Res lane switched off, or its layer moved to another instrument, gives
/// the drum gear CC 74 or 71 back at 64 on the drum's own channel, as a MIDI Inst. gets it.
#[test]
fn a_midi_drum_gets_each_filter_cc_at_64_when_its_lane_goes_off_or_leaves() {
    for controller in [74, 71] {
        for leaves in [false, true] {
            let mut runner = shared_channel_runner();
            runner.instruments[1].kind = InstrumentType::Synth;
            set_filter_lane(&mut runner.layers[0].link, controller, true);
            runner.rebuild_menu();
            runner.refresh_all_layer_links();
            let press = device_input(&mut runner, json!({ "type": "grid_press", "x": 2, "y": 3 }));
            runner.messages_without_snapshot().unwrap();
            assert!(midi_filter_ccs(&press)
                .iter()
                .any(|&(channel, sent, _)| (channel, sent) == (CHANNEL, controller)));
            let messages = if leaves {
                for key in [
                    "layers.0.link.mapping.activate.slot",
                    "layers.0.link.mapping.stable.slot",
                    "layers.0.link.mapping.deactivate.slot",
                ] {
                    runner.edit_menu_key(key, 1).unwrap();
                }
                assert_ne!(runner.layers[0].link.activate.slot, 0);
                runner.messages_without_snapshot().unwrap()
            } else {
                switch_off(&mut runner, controller)
            };
            assert_eq!(
                midi_filter_ccs(&messages),
                vec![(CHANNEL, controller, 64)],
                "{controller} leaves {leaves}"
            );
            assert!(
                !audio(&messages).iter().any(|event| matches!(
                    event,
                    MusicalEvent::Cc {
                        channel: 0,
                        controller: 71 | 74 | 135,
                        ..
                    }
                )),
                "{controller} leaves {leaves}"
            );
        }
    }
}

/// A MIDI Drum with its MIDI toggle off sends nothing on any channel when its Filter lane
/// switches off.
#[test]
fn a_midi_drum_with_its_midi_toggle_off_gets_no_filter_cc() {
    for controller in [74, 71] {
        let mut runner = shared_channel_runner();
        runner.instruments[0].midi_drum.settings.enabled = false;
        set_filter_lane(&mut runner.layers[0].link, controller, true);
        runner.rebuild_menu();
        device_input(&mut runner, json!({ "type": "grid_press", "x": 2, "y": 3 }));
        runner.messages_without_snapshot().unwrap();
        let messages = switch_off(&mut runner, controller);
        assert!(midi_filter_ccs(&messages).is_empty(), "{controller}");
    }
}

/// A Filter lane leaving a MIDI Drum leaves its channel to the value another layer's lane of that
/// kind plays on a MIDI Inst. there; a lane leaving both sends one 64.
#[test]
fn a_shared_midi_channel_gets_one_filter_64_or_the_value_of_the_lane_that_stays() {
    for controller in [74, 71] {
        let mut runner = shared_channel_runner();
        set_filter_lane(&mut runner.layers[0].link, controller, true);
        set_filter_lane(&mut runner.layers[1].link, controller, true);
        runner.rebuild_menu();
        let stays = tap(&mut runner, 1, 6);
        assert_ne!(tap(&mut runner, 0, 2), stays);
        let messages = switch_off(&mut runner, controller);
        assert_eq!(
            midi_filter_ccs(&messages),
            vec![(CHANNEL, controller, stays)],
            "{controller}"
        );

        let mut runner = shared_channel_runner();
        runner.layers[0].link.deactivate.slot = 1;
        runner.layers[0].link.deactivate.action = TriggerAction::NoteOn;
        set_filter_lane(&mut runner.layers[0].link, controller, true);
        runner.rebuild_menu();
        tap_on_both(&mut runner);
        let messages = switch_off(&mut runner, controller);
        assert_eq!(
            midi_filter_ccs(&messages),
            vec![(CHANNEL, controller, 64)],
            "{controller}"
        );
    }
}

/// A layer that leaves the MIDI Drum but keeps its Filter lane on the MIDI Inst. sharing the
/// drum's channel leaves that channel at the lane's value: it still plays the gear there. With the MIDI
/// Inst. on another channel the same move gives the drum's channel its 64.
#[test]
fn a_layer_leaving_one_slot_of_a_channel_leaves_it_to_the_slot_it_still_plays() {
    for controller in [74, 71] {
        for (inst_channel, stays) in [(CHANNEL, true), (CHANNEL + 1, false)] {
            let mut runner = shared_channel_runner();
            runner.instruments[1].midi_channel = inst_channel + 1;
            runner.layers[0].link.deactivate.slot = 1;
            runner.layers[0].link.deactivate.action = TriggerAction::NoteOn;
            set_filter_lane(&mut runner.layers[0].link, controller, true);
            runner.rebuild_menu();
            let played = tap_on_both(&mut runner);
            for key in [
                "layers.0.link.mapping.activate.slot",
                "layers.0.link.mapping.stable.slot",
            ] {
                runner.edit_menu_key(key, 1).unwrap();
            }
            assert_eq!(runner.layers[0].link.activate.slot, 1);
            let messages = runner.messages_without_snapshot().unwrap();
            assert_eq!(
                midi_filter_ccs(&messages),
                vec![(CHANNEL, controller, if stays { played } else { 64 })],
                "{controller} {inst_channel}"
            );
        }
    }
}

/// An internal slot whose Filter lane leaves forgets its CC, but its Send MIDI copy channel goes to
/// the value another layer's lane plays on a MIDI Inst. there.
#[test]
fn a_send_midi_copy_channel_goes_to_the_value_another_lane_plays_there() {
    let mut runner = shared_channel_runner();
    runner.midi.send_instruments = MidiSendInstruments::All;
    runner.instruments[0].kind = InstrumentType::Synth;
    runner.instruments[1].midi_channel = 1;
    set_filter_lane(&mut runner.layers[0].link, 74, true);
    set_filter_lane(&mut runner.layers[1].link, 74, true);
    runner.rebuild_menu();
    let stays = tap(&mut runner, 1, 6);
    tap(&mut runner, 0, 2);
    let messages = switch_off(&mut runner, 74);
    let slot_ccs: Vec<(u8, u8)> = audio(&messages)
        .into_iter()
        .filter_map(|event| match event {
            MusicalEvent::Cc {
                channel: 0,
                controller: controller @ (74 | 135),
                value,
            } => Some((controller, value)),
            _ => None,
        })
        .collect();
    assert_eq!(slot_ccs, vec![(135, 74)]);
    assert_eq!(midi_filter_ccs(&messages), vec![(0, 74, stays)]);
}
