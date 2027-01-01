//! What a layer that pauses, starts over or closes its Trigger Gate leaves sounding of the notes it
//! shares an instrument, a pitch or a MIDI voice with.

use super::super::first_step::clocks;
use super::super::midi_note_in::send_note;
use super::*;

const STOPS: [LaunchAction; 2] = [PauseLayer, RestartLayer];

fn finger(runner: &mut NativeRunner, down: bool) -> Vec<RunnerMessage> {
    let kind = if down { "grid_press" } else { "grid_release" };
    device_input(runner, json!({ "type": kind, "x": 6, "y": 5 }))
}

/// The note-offs on `channel`, an instrument's or a MIDI one.
fn note_offs(messages: &[RunnerMessage], midi: bool, channel: usize) -> usize {
    let events = routed_events(messages, midi).into_iter();
    events
        .filter(|event| {
            matches!(event, MusicalEvent::NoteOff { channel: on, .. } if usize::from(*on) == channel)
        })
        .count()
}

/// The band with L4 as Keys at step quantize in view, L2 playing instrument `world_slot`, playing.
fn keys_beside_a_world(world_slot: usize) -> NativeRunner {
    let mut runner = band();
    runner.select_layer_behavior(PATTERN, "keys").unwrap();
    runner.select_active_layer(PATTERN).unwrap();
    set_menu_enum(&mut runner, "layers.3.build.keys.quantize", "step");
    share_instrument(&mut runner, WORLD, world_slot);
    press_play(&mut runner);
    runner
}

fn share_instrument(runner: &mut NativeRunner, layer: usize, slot: usize) {
    let link = &mut runner.layers[layer].link;
    link.activate.slot = slot;
    link.deactivate.slot = slot;
    link.stable.slot = slot;
    runner.refresh_all_layer_links();
}

fn close_gate(runner: &mut NativeRunner, layer: usize) {
    held(runner, "button_combined_modifier", |runner| {
        grid_tap(runner, 0, layer)
    });
    assert_eq!(
        runner.layers[layer].link.trigger_probability_mode,
        TriggerProbabilityMode::Zero
    );
}

/// A quantized key held on L4 is not L2's to end, and L2's own notes go.
#[test]
fn a_layer_that_stops_leaves_another_layers_notes_on_a_shared_instrument() {
    for how in ["pause", "launch", "restart"] {
        let mut runner = keys_beside_a_world(PATTERN);
        run_to(&mut runner, 10);
        finger(&mut runner, true);
        run_to(&mut runner, 14);
        let origin = |runner: &NativeRunner, layer: usize| {
            let keys = runner.held_keys.keys_of(PATTERN as u8).into_iter();
            keys.filter(|(_, _, holds, origin, ..)| *holds && origin.0 == Some(layer))
                .map(|(pitch, ..)| pitch)
                .collect::<Vec<_>>()
        };
        let key = origin(&runner, PATTERN);
        assert_eq!(key.len(), 1, "{how}");
        assert!(!origin(&runner, WORLD).is_empty(), "{how}");
        match how {
            "pause" => tap_and_land(&mut runner, PauseLayer, WORLD),
            "launch" => tap_and_land(&mut runner, RestartLayer, WORLD),
            _ => runner.restart_layer(WORLD).unwrap(),
        }
        assert_eq!(origin(&runner, PATTERN), key, "{how}: cut");
        if how != "launch" {
            assert!(origin(&runner, WORLD).is_empty(), "{how}: hangs");
        }
        finger(&mut runner, false);
        internal_pulses(&mut runner, 12);
        assert!(origin(&runner, PATTERN).is_empty(), "{how}: hangs");
    }
}

/// A One-Shot that ignores note-offs rings out, as at a transport pause.
#[test]
fn a_one_shot_that_ignores_note_offs_rings_out_through_a_stop() {
    for action in STOPS {
        let mut runner = band();
        runner.instruments[SCAN].note_behavior = NoteBehavior::Oneshot;
        runner.instruments[SCAN].note_off_cuts = false;
        press_play(&mut runner);
        run_to(&mut runner, 14);
        set_launch_at(&mut runner, Step);
        tap(&mut runner, action, SCAN);
        let messages = run_to(&mut runner, 24);
        assert_eq!(note_offs(&messages, false, SCAN), 0, "{action:?}");
    }
}

/// A Notes In key on a Retrig stamp is out of the Arp between two hits; a gate closing there ends
/// it with the hits still to come.
#[test]
fn a_gate_closing_between_two_retrig_hits_ends_a_notes_in_key_in_the_arp() {
    let mut runner = band();
    runner.test_set_midi_enabled(true);
    runner.select_layer_behavior(LOOPER, "keys").unwrap();
    runner.select_active_layer(LOOPER).unwrap();
    let link = &mut runner.layers[LOOPER].link;
    link.activate.slot = LOOPER;
    link.set_stamp(1, "0", 3);
    link.delay_stamp_tiles = [1; 64];
    link.arp.mode = ArpMode::Up;
    link.arp.octave_spread = 0;
    link.arp.gate_pct = 25;
    runner.refresh_all_layer_links();
    runner.transport.layer_algorithm_step_pulses[LOOPER] = 96;
    press_play(&mut runner);
    run_to(&mut runner, 97);
    let note = (0..127)
        .find(|note| runner.layers[LOOPER].engine.tile_for_note(*note).is_some())
        .unwrap();
    send_note(&mut runner, [0x92, note, 90]);
    let between = |runner: &NativeRunner| {
        !runner.delayed_link_events[LOOPER].is_empty()
            && runner.link_arp.pools[LOOPER]
                .iter()
                .all(|pool| pool.keys.is_empty())
    };
    while !between(&runner) {
        internal_pulses(&mut runner, 1);
        assert!(
            runner.transport.current_ppqn_pulse < 190,
            "never between hits"
        );
    }
    close_gate(&mut runner, LOOPER);
    let heard = notes_of(&pulse_by_pulse(&mut runner, 288), LOOPER);
    assert!(heard.is_empty(), "{heard:?} hangs");
    send_note(&mut runner, [0x82, note, 0]);
    assert!(notes_of(&pulse_by_pulse(&mut runner, 96), LOOPER).is_empty());
}

/// The band with the live keys of L3, the Looper, on its own instrument, and the note its first
/// step strikes.
fn loop_with_live_keys() -> (NativeRunner, u8) {
    let mut runner = band();
    runner.test_set_midi_enabled(true);
    runner.layers[LOOPER].link.activate.slot = LOOPER;
    runner.refresh_all_layer_links();
    let engine = &runner.layers[LOOPER].engine;
    let pitch = (0..127).find(|note| engine.tile_for_note(*note) == Some(0));
    (runner, pitch.unwrap())
}

#[test]
fn a_gate_closing_ends_a_notes_in_key_its_layer_struck_too() {
    let (mut runner, pitch) = loop_with_live_keys();
    press_play(&mut runner);
    run_to(&mut runner, 86);
    send_note(&mut runner, [0x92, pitch, 90]);
    let struck = notes_of(&run_to(&mut runner, 92), LOOPER);
    assert_eq!(struck, [pitch]);
    close_gate(&mut runner, LOOPER);
    assert!(held_on(&runner, LOOPER).is_empty());
    let up = send_note(&mut runner, [0x82, pitch, 0]);
    assert_eq!(note_offs(&up, false, LOOPER), 0);
}

/// Under a hard swing one external clock brings the step that strikes the key and the beat the
/// layer pauses on.
#[test]
fn a_notes_in_key_struck_on_the_clock_that_pauses_its_layer_sounds_on() {
    let (mut runner, pitch) = loop_with_live_keys();
    (runner.transport.swing_a, runner.transport.swing_b) = (7, 1);
    runner.transport.layer_algorithm_step_pulses[LOOPER] = 3;
    runner.transport.sync_source = SyncSource::External;
    runner.midi.respond_to_start_stop = true;
    runner.send(HostMessage::MidiRealtimeStart).unwrap();
    clocks(&mut runner, 1);
    while runner.transport.current_ppqn_pulse < 47 {
        clocks(&mut runner, 1);
    }
    assert_eq!(runner.transport.swung_ppqn_pulse, 44);
    set_launch_at(&mut runner, Beat);
    tap(&mut runner, PauseLayer, LOOPER);
    send_note(&mut runner, [0x92, pitch, 90]);
    let messages = clocks(&mut runner, 1);
    assert!(paused(&runner, LOOPER));
    assert_eq!(notes_of(&messages, LOOPER), [pitch]);
    assert_eq!(held_on(&runner, LOOPER), [pitch]);
    send_note(&mut runner, [0x82, pitch, 0]);
    assert!(held_on(&runner, LOOPER).is_empty());
}

/// Two MIDI Inst. slots on one channel: L4's finger and L1's step hold one note there, and L1
/// stopping or its gate closing leaves the finger's sounding until it goes up.
#[test]
fn a_finger_keeps_the_midi_note_another_slot_lets_go_of() {
    for how in ["transport pause", "pause", "launch", "gate"] {
        let mut runner = band();
        runner.test_set_midi_enabled(true);
        runner.select_layer_behavior(PATTERN, "keys").unwrap();
        runner.select_active_layer(PATTERN).unwrap();
        for slot in [SCAN, PATTERN] {
            runner.instruments[slot].kind = InstrumentType::Midi;
            runner.instruments[slot].midi_enabled = true;
            runner.instruments[slot].midi_channel = 5;
        }
        runner.layers[SCAN].link.scan_unit = "1/1".into();
        share_instrument(&mut runner, PATTERN, PATTERN);
        press_play(&mut runner);
        run_to(&mut runner, 4);
        let [pitch] = held_on(&runner, SCAN)[..] else {
            panic!("the scan holds one note");
        };
        // The row plays one pitch; its last tile is none a Launch page tap below lets go.
        let tile = runner.layers[PATTERN].engine.tile_for_note(pitch).unwrap() + 7;
        let finger = |runner: &mut NativeRunner, kind: &str| {
            let (x, y) = (tile % GRID_WIDTH, tile / GRID_WIDTH);
            let messages = device_input(runner, json!({ "type": kind, "x": x, "y": y }));
            note_offs(&messages, true, 4)
        };
        finger(&mut runner, "grid_press");
        assert_eq!(held_on(&runner, SCAN), [pitch]);
        assert_eq!(held_on(&runner, PATTERN), [pitch]);
        match how {
            "transport pause" => play_key(&mut runner),
            "pause" => tap_and_land(&mut runner, PauseLayer, SCAN),
            "launch" => tap_and_land(&mut runner, RestartLayer, SCAN),
            _ => close_gate(&mut runner, SCAN),
        }
        assert_eq!(held_on(&runner, PATTERN), [pitch], "{how}: cut");
        assert_eq!(finger(&mut runner, "grid_release"), 1, "{how}");
    }
}

/// A tap still waiting for its step when a pause comes plays after it only if it went up before.
#[test]
fn a_quantized_press_let_go_during_a_pause_does_not_play_after_it() {
    for (pauses_layer, release_first) in
        [(false, false), (false, true), (true, false), (true, true)]
    {
        let case = format!("layer {pauses_layer}, released first {release_first}");
        let mut runner = keys_beside_a_world(WORLD);
        let toggle = |runner: &mut NativeRunner| {
            if pauses_layer {
                tap_and_land(runner, PauseLayer, PATTERN);
            } else {
                play_key(runner);
            }
        };
        run_to(&mut runner, 14);
        finger(&mut runner, true);
        if release_first {
            finger(&mut runner, false);
        }
        toggle(&mut runner);
        if !release_first {
            finger(&mut runner, false);
        }
        runner.held_keys.trace.struck.clear();
        toggle(&mut runner);
        pulse_by_pulse(&mut runner, 48);
        let struck = runner.held_keys.trace.struck.iter();
        let struck = struck.filter(|((slot, ..), _)| *slot == PATTERN as u8);
        assert_eq!(struck.count(), usize::from(release_first), "{case}");
        assert!(held_on(&runner, PATTERN).is_empty(), "{case}: hangs");
    }
}

/// A note moves a paused layer's Scan Axis: that layer lets go of what it left sounding, and the
/// layer that played the note, on the same instrument, sounds on.
#[test]
fn a_setting_moved_on_a_paused_layer_cuts_no_other_layers_notes() {
    let heard = [false, true].map(|moved| {
        let mut runner = band();
        share_instrument(&mut runner, WORLD, SCAN);
        press_play(&mut runner);
        run_to(&mut runner, 10);
        tap_and_land(&mut runner, PauseLayer, WORLD);
        if moved {
            let mut axis = number_binding("layers.1.link.scanAxis", "Scan Axis", 0, 1, 1);
            axis.kind = "enum".into();
            axis.options = vec!["columns".into(), "rows".into()];
            runner.layers[SCAN].param_mods.slots_mut(ModulationAxis::X)[0] = Some(axis);
        }
        let pulses = (0..200).map(|_| {
            internal_pulses(&mut runner, 1);
            (held_on(&runner, SCAN), runner.layers[WORLD].link.scan_axis)
        });
        pulses.unzip::<_, _, Vec<_>, Vec<_>>()
    });
    let [(plain, still), (sounding, axes)] = heard;
    assert!(still.iter().all(|axis| *axis == still[0]));
    assert!(axes.contains(&ScanAxis::Rows) && axes.contains(&ScanAxis::Columns));
    assert_eq!(sounding, plain);
}
