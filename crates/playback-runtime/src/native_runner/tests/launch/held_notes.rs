//! What a pausing layer lets go and what stays down: its own notes, queues and Arp turns end at the
//! moment it pauses; a finger's and a Notes In key go on, arpeggiated or not, until they go up.

use super::super::midi_note_in::send_note;
use super::*;

fn looper_in_view() -> NativeRunner {
    let mut runner = band();
    runner.test_set_midi_enabled(true);
    runner.select_active_layer(LOOPER).unwrap();
    runner.layers[LOOPER].link.live_slot = LOOPER;
    runner.refresh_all_layer_links();
    runner
}

fn finger(runner: &mut NativeRunner, down: bool) -> Vec<RunnerMessage> {
    let kind = if down { "grid_press" } else { "grid_release" };
    device_input(runner, json!({ "type": kind, "x": 6, "y": 5 }))
}

fn hold_both(runner: &mut NativeRunner) {
    finger(runner, true);
    send_note(runner, [0x92, 30, 90]);
}

fn let_go_of_both(runner: &mut NativeRunner) {
    finger(runner, false);
    send_note(runner, [0x82, 30, 0]);
}

#[test]
fn fingers_and_notes_in_keys_sound_through_a_pause() {
    for at in ChangeAt::ALL {
        let mut runner = looper_in_view();
        set_launch_at(&mut runner, at);
        press_play(&mut runner);
        run_to(&mut runner, 24);
        let before = held_on(&runner, LOOPER);
        hold_both(&mut runner);
        let both = held_on(&runner, LOOPER);
        assert_eq!(both.len(), before.len() + 2, "{before:?}, {both:?}");
        // The loop's own keys, as the live ones change as nothing but fingers do.
        let live: Vec<u8> = both
            .into_iter()
            .filter(|key| !before.contains(key))
            .collect();
        tap(&mut runner, Pause, LOOPER);
        while !runner.play_live.launch[LOOPER].paused {
            internal_pulses(&mut runner, 1);
        }
        assert_eq!(held_on(&runner, LOOPER), live, "{at:?}");
        let heard = pulse_by_pulse(&mut runner, 200);
        assert!(notes_of(&heard, LOOPER).is_empty());
        assert_eq!(held_on(&runner, LOOPER), live, "{at:?}");
        let_go_of_both(&mut runner);
        assert_eq!(held_on(&runner, LOOPER), Vec::<u8>::new(), "{at:?}");

        hold_both(&mut runner);
        assert_eq!(held_on(&runner, LOOPER).len(), 2, "pressed while paused");
        tap(&mut runner, Pause, LOOPER);
        internal_pulses(&mut runner, 200);
        let_go_of_both(&mut runner);
        assert!(!runner.play_live.launch[LOOPER].paused);
    }
}

#[test]
fn the_arp_goes_on_with_the_live_keys_alone() {
    for frozen in [false, true] {
        let mut runner = looper_in_view();
        let arp = &mut runner.layers[LOOPER].link.arp;
        arp.mode = ArpMode::Up;
        arp.octave_spread = 1;
        press_play(&mut runner);
        run_to(&mut runner, 24);
        hold_both(&mut runner);
        run_to(&mut runner, 60);
        tap(&mut runner, Pause, LOOPER);
        if frozen {
            tap(&mut runner, Freeze, LOOPER);
        }
        run_to(&mut runner, 96);
        let heard = notes_of(&run_to(&mut runner, 192), LOOPER);
        let mut pitches = heard.clone();
        pitches.sort_unstable();
        pitches.dedup();
        assert!(heard.len() >= 8, "{heard:?}");
        assert!(pitches.contains(&30) && pitches.len() <= 4, "{pitches:?}");
        let_go_of_both(&mut runner);
        let heard = pulse_by_pulse(&mut runner, 100);
        assert_eq!(notes_of(&heard, LOOPER), Vec::<u8>::new());
        assert_eq!(held_on(&runner, LOOPER), Vec::<u8>::new());
    }
}

/// A delayed note and a Retrig still to come go with the pause, and what they held ends.
#[test]
fn a_pause_drops_what_a_delay_stamp_still_had_to_play() {
    let mut runner = band();
    runner.layers[SCAN].link.set_stamp(1, "1/4", 2);
    runner.layers[SCAN].link.delay_stamp_tiles = [1; 64];
    runner.refresh_all_layer_links();
    press_play(&mut runner);
    run_to(&mut runner, 24);
    set_launch_at(&mut runner, Step);
    tap(&mut runner, Pause, SCAN);
    let heard = notes_of(&run_to(&mut runner, 35), SCAN);
    assert!(!heard.is_empty(), "the step it still plays has its repeats");
    let heard = run_to(&mut runner, 200);
    assert_eq!(notes_of(&heard, SCAN), Vec::<u8>::new());
    assert_eq!(held_on(&runner, SCAN), Vec::<u8>::new());
}

/// A beat that falls inside a step of the layer ends its notes on the beat, not a step later.
#[test]
fn a_pause_inside_a_step_ends_the_notes_there() {
    for swing in [(1, 1), (2, 1)] {
        let mut runner = band();
        (runner.transport.swing_a, runner.transport.swing_b) = swing;
        runner.layers[SCAN].link.scan_unit = "1/2".into();
        runner.refresh_all_layer_links();
        set_launch_at(&mut runner, Beat);
        press_play(&mut runner);
        run_to(&mut runner, 1);
        tap(&mut runner, Pause, SCAN);
        run_to(&mut runner, 23);
        assert_eq!(held_on(&runner, SCAN).len(), 1);
        run_to(&mut runner, 24);
        assert_eq!(held_on(&runner, SCAN), Vec::<u8>::new());
        assert!(runner.layers[SCAN].pending_drain.is_none());
    }
}

/// L4 as a Keys layer at step quantize on a Hold instrument, playing, with Launch At at `beat`.
fn quantized_keys() -> NativeRunner {
    let mut runner = band();
    runner.select_layer_behavior(PATTERN, "keys").unwrap();
    runner.select_active_layer(PATTERN).unwrap();
    set_menu_enum(&mut runner, "layers.3.build.keys.quantize", "step");
    runner.layers[PATTERN].link.scan_mode = ScanMode::None;
    runner.refresh_all_layer_links();
    press_play(&mut runner);
    set_launch_at(&mut runner, Beat);
    runner
}

/// Keys has no world of its own, so on a frozen layer a quantized press and release go on landing
/// at the layer's next step.
#[test]
fn quantized_keys_play_on_a_frozen_layer_and_let_go() {
    for lift_at in [22, 62] {
        let mut runner = quantized_keys();
        run_to(&mut runner, 10);
        finger(&mut runner, true);
        run_to(&mut runner, 14);
        let held = held_on(&runner, PATTERN);
        assert_eq!(held.len(), 1);
        tap(&mut runner, Freeze, PATTERN);
        run_to(&mut runner, lift_at);
        assert_eq!(runner.play_live.launch[PATTERN].frozen, lift_at > 24);
        finger(&mut runner, false);
        assert_eq!(held_on(&runner, PATTERN), held);
        run_to(&mut runner, lift_at.next_multiple_of(12));
        assert_eq!(held_on(&runner, PATTERN), Vec::<u8>::new(), "{lift_at}");
        assert!(runner.play_live.launch[PATTERN].frozen);
    }

    for tap_at in [22, 64] {
        let mut runner = quantized_keys();
        run_to(&mut runner, 10);
        tap(&mut runner, Freeze, PATTERN);
        run_to(&mut runner, tap_at);
        finger(&mut runner, true);
        finger(&mut runner, false);
        let step = tap_at.next_multiple_of(12);
        let early = run_to(&mut runner, step - 1);
        assert!(notes_of(&early, PATTERN).is_empty());
        let heard = run_to(&mut runner, step);
        assert_eq!(notes_of(&heard, PATTERN).len(), 1, "tapped at {tap_at}");
        run_to(&mut runner, step + 12);
        assert_eq!(held_on(&runner, PATTERN), Vec::<u8>::new());
    }
}

/// A paused layer plays no step a quantized press could wait for, so it sounds at once, as while the
/// transport is paused.
#[test]
fn quantized_keys_sound_at_once_on_a_paused_layer() {
    let mut runner = quantized_keys();
    run_to(&mut runner, 10);
    stop_at_once(&mut runner, Pause, PATTERN);
    run_to(&mut runner, 51);
    finger(&mut runner, true);
    assert_eq!(held_on(&runner, PATTERN).len(), 1);
    run_to(&mut runner, 80);
    assert_eq!(held_on(&runner, PATTERN).len(), 1);
    finger(&mut runner, false);
    assert_eq!(held_on(&runner, PATTERN), Vec::<u8>::new());
}

/// A quantized key that a step has struck ends with its layer's own notes, going dark, at Pause
/// Layer, a restart and a transport pause. Still down, it sounds again from the next step the layer
/// plays; let go before that, it stays silent.
#[test]
fn a_struck_quantized_key_comes_back_with_the_next_step_while_it_is_down() {
    let pauses = ["pause layer", "transport pause"];
    for case in [
        &pauses[..],
        &["launch layer", "restart layer", "midi start"],
    ]
    .concat()
    {
        for let_go in [false, true] {
            let mut runner = quantized_keys();
            runner.midi.respond_to_start_stop = true;
            runner.test_set_midi_enabled(true);
            run_to(&mut runner, 10);
            finger(&mut runner, true);
            run_to(&mut runner, 14);
            let key = held_on(&runner, PATTERN);
            assert_eq!(key.len(), 1, "{case}");
            match case {
                "pause layer" => stop_at_once(&mut runner, Pause, PATTERN),
                "launch layer" => stop_at_once(&mut runner, Launch, PATTERN),
                "restart layer" => runner.restart_layer(PATTERN).unwrap(),
                "transport pause" => play_key(&mut runner),
                _ => {
                    runner.send(HostMessage::MidiRealtimeStart).unwrap();
                }
            }
            let lit = |runner: &NativeRunner| place(runner, PATTERN).0[5 * GRID_WIDTH + 6];
            if !["launch layer", "midi start"].contains(&case) {
                assert!(held_on(&runner, PATTERN).is_empty(), "{case}");
                assert!(!lit(&runner), "{case}: lit without a note");
            }
            if let_go {
                finger(&mut runner, false);
            }
            match case {
                "pause layer" => stop_at_once(&mut runner, Pause, PATTERN),
                "transport pause" => play_key(&mut runner),
                _ => {}
            }
            let heard = notes_of(&pulse_by_pulse(&mut runner, 48), PATTERN);
            if let_go {
                assert!(
                    heard.is_empty() || case == "midi start",
                    "{case}: {heard:?}"
                );
                assert!(held_on(&runner, PATTERN).is_empty(), "{case}: hangs");
                continue;
            }
            assert!(heard.len() <= 1, "{case}: {heard:?}");
            assert_eq!(held_on(&runner, PATTERN), key, "{case}: silent");
            assert!(lit(&runner), "{case}");
            finger(&mut runner, false);
            internal_pulses(&mut runner, 12);
            assert!(held_on(&runner, PATTERN).is_empty(), "{case}: hangs");
            assert!(!lit(&runner), "{case}");
        }
    }
}

/// Stop ends a struck quantized key for good: it stays lit under the finger, is not struck again by
/// the next Play, and goes dark as it goes up.
#[test]
fn stop_ends_a_struck_quantized_key_until_its_next_press() {
    for plays_on in [false, true] {
        let mut runner = quantized_keys();
        run_to(&mut runner, 10);
        finger(&mut runner, true);
        run_to(&mut runner, 14);
        held(&mut runner, "button_shift", play_key);
        let lit = |runner: &NativeRunner| place(runner, PATTERN).0[5 * GRID_WIDTH + 6];
        assert!(held_on(&runner, PATTERN).is_empty() && lit(&runner));
        if plays_on {
            play_key(&mut runner);
            run_to(&mut runner, 48);
            assert!(held_on(&runner, PATTERN).is_empty());
        }
        finger(&mut runner, false);
        assert!(
            !lit(&runner),
            "plays on {plays_on}: lit with no finger on it"
        );
    }
}

/// A finger's key on an Arp with a Retrig is out of the Arp between two hits; a pause or a restart
/// there keeps it all the same, and one let go before or right after it stays away.
#[test]
fn a_retrig_between_two_hits_keeps_its_key_in_the_arp() {
    for case in [
        "pause layer",
        "launch layer",
        "restart layer",
        "transport pause",
        "midi start",
    ] {
        for let_go in ["never", "before", "after"] {
            let mut runner = looper_in_view();
            runner.midi.respond_to_start_stop = true;
            runner.select_layer_behavior(LOOPER, "keys").unwrap();
            let link = &mut runner.layers[LOOPER].link;
            link.set_stamp(1, "0", 3);
            link.delay_stamp_tiles = [1; 64];
            link.arp.mode = ArpMode::Up;
            link.arp.octave_spread = 0;
            link.arp.gate_pct = 25;
            runner.refresh_all_layer_links();
            runner.transport.layer_algorithm_step_pulses[LOOPER] = 96;
            press_play(&mut runner);
            run_to(&mut runner, 97);
            finger(&mut runner, true);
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
            if let_go == "before" {
                finger(&mut runner, false);
            }
            match case {
                "pause layer" => stop_at_once(&mut runner, Pause, LOOPER),
                "launch layer" => stop_at_once(&mut runner, Launch, LOOPER),
                "restart layer" => runner.restart_layer(LOOPER).unwrap(),
                "transport pause" => play_key(&mut runner),
                _ => {
                    runner.send(HostMessage::MidiRealtimeStart).unwrap();
                }
            }
            if let_go == "after" {
                finger(&mut runner, false);
            }
            if case == "transport pause" {
                play_key(&mut runner);
            }
            let heard = notes_of(&pulse_by_pulse(&mut runner, 288), LOOPER);
            if let_go != "never" {
                assert!(heard.is_empty(), "{case}: {heard:?}, let go {let_go}");
                continue;
            }
            assert!(heard.len() > 30, "{case}: {} notes", heard.len());
            finger(&mut runner, false);
            internal_pulses(&mut runner, 1);
            let heard = notes_of(&pulse_by_pulse(&mut runner, 96), LOOPER);
            assert!(heard.is_empty(), "{case}: {heard:?} hangs");
        }
    }
}
