//! What a pausing layer lets go and what stays down: its own notes, queues and Arp turns end at the
//! moment it pauses; a finger's and a Notes In key go on, arpeggiated or not, until they go up.

use super::super::midi_note_in::send_note;
use super::*;

fn looper_in_view() -> NativeRunner {
    let mut runner = band();
    runner.test_set_midi_enabled(true);
    runner.select_active_layer(LOOPER).unwrap();
    runner.layers[LOOPER].link.activate.slot = LOOPER;
    runner.refresh_all_layer_links();
    runner
}

fn finger(runner: &mut NativeRunner, down: bool) -> Vec<RunnerMessage> {
    let kind = if down { "grid_press" } else { "grid_release" };
    device_input(runner, json!({ "type": kind, "x": 6, "y": 5 }))
}

/// Presses a tile with a finger and another with a key, whose note it returns.
fn hold_both(runner: &mut NativeRunner) -> u8 {
    finger(runner, true);
    let key = key_beside_the_finger(runner, LOOPER);
    send_note(runner, [0x92, key, 90]);
    key
}

fn let_go_of_both(runner: &mut NativeRunner, key: u8) {
    finger(runner, false);
    send_note(runner, [0x82, key, 0]);
}

#[test]
fn fingers_and_notes_in_keys_sound_through_a_pause() {
    for at in LaunchAt::ALL {
        let mut runner = looper_in_view();
        set_launch_at(&mut runner, at);
        press_play(&mut runner);
        run_to(&mut runner, 24);
        let before = held_on(&runner, LOOPER);
        let key = hold_both(&mut runner);
        let both = held_on(&runner, LOOPER);
        assert_eq!(both.len(), before.len() + 2, "{before:?}, {both:?}");
        // The loop's own keys, as the live ones change as nothing but fingers do.
        let live: Vec<u8> = both
            .into_iter()
            .filter(|key| !before.contains(key))
            .collect();
        tap(&mut runner, PauseLayer, LOOPER);
        while !paused(&runner, LOOPER) {
            internal_pulses(&mut runner, 1);
        }
        assert_eq!(held_on(&runner, LOOPER), live, "{at:?}");
        let heard = pulse_by_pulse(&mut runner, 200);
        assert!(notes_of(&heard, LOOPER).is_empty());
        assert_eq!(held_on(&runner, LOOPER), live, "{at:?}");
        let_go_of_both(&mut runner, key);
        assert_eq!(held_on(&runner, LOOPER), Vec::<u8>::new(), "{at:?}");

        let key = hold_both(&mut runner);
        assert_eq!(held_on(&runner, LOOPER).len(), 2, "pressed while paused");
        tap(&mut runner, PauseLayer, LOOPER);
        internal_pulses(&mut runner, 200);
        let_go_of_both(&mut runner, key);
        assert!(!paused(&runner, LOOPER));
    }
}

#[test]
fn the_arp_goes_on_with_the_live_keys_alone() {
    {
        let mut runner = looper_in_view();
        let arp = &mut runner.layers[LOOPER].link.arp;
        arp.mode = ArpMode::Up;
        arp.octave_spread = 1;
        press_play(&mut runner);
        run_to(&mut runner, 24);
        let key = hold_both(&mut runner);
        run_to(&mut runner, 60);
        tap(&mut runner, PauseLayer, LOOPER);
        run_to(&mut runner, 96);
        let heard = notes_of(&run_to(&mut runner, 192), LOOPER);
        let mut pitches = heard.clone();
        pitches.sort_unstable();
        pitches.dedup();
        assert!(heard.len() >= 8, "{heard:?}");
        assert!(pitches.len() == 4, "{pitches:?}");
        let_go_of_both(&mut runner, key);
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
    tap(&mut runner, PauseLayer, SCAN);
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
        tap(&mut runner, PauseLayer, SCAN);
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

/// A paused layer plays no step a quantized press could wait for, so it sounds at once, as while the
/// transport is paused.
#[test]
fn quantized_keys_sound_at_once_on_a_paused_layer() {
    let mut runner = quantized_keys();
    run_to(&mut runner, 10);
    tap_and_land(&mut runner, PauseLayer, PATTERN);
    run_to(&mut runner, 51);
    finger(&mut runner, true);
    assert_eq!(held_on(&runner, PATTERN).len(), 1);
    run_to(&mut runner, 80);
    assert_eq!(held_on(&runner, PATTERN).len(), 1);
    finger(&mut runner, false);
    assert_eq!(held_on(&runner, PATTERN), Vec::<u8>::new());
}

/// The note of a quantized key that a step has struck ends with its layer's own notes at Pause Layer, a
/// restart and a transport pause; its tile stays lit as long as it is down. Still down, it sounds again
/// from the next step the layer plays; let go before that, it stays silent.
#[test]
fn a_struck_quantized_key_comes_back_with_the_next_step_while_it_is_down() {
    let pauses = ["pause layer", "transport pause"];
    for case in [
        &pauses[..],
        &["launch restart", "restart layer", "midi start"],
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
                "pause layer" => tap_and_land(&mut runner, PauseLayer, PATTERN),
                "launch restart" => tap_and_land(&mut runner, RestartLayer, PATTERN),
                "restart layer" => runner.restart_layer(PATTERN).unwrap(),
                "transport pause" => play_key(&mut runner),
                _ => {
                    runner.send(HostMessage::MidiRealtimeStart).unwrap();
                }
            }
            let lit = |runner: &NativeRunner| place(runner, PATTERN).0[5 * GRID_WIDTH + 6];
            if !["launch restart", "midi start"].contains(&case) {
                assert!(held_on(&runner, PATTERN).is_empty(), "{case}");
                assert!(lit(&runner), "{case}: still down");
            }
            if let_go {
                finger(&mut runner, false);
            }
            match case {
                "pause layer" => tap_and_land(&mut runner, PauseLayer, PATTERN),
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

/// A key pressed while the layer or the transport stands still sounds at once, so no step strikes it
/// again, whether a step had struck it before the pause or a tap was still waiting for one.
#[test]
fn a_key_pressed_while_paused_is_not_struck_again() {
    for struck in [false, true] {
        for transport in [false, true] {
            let mut runner = quantized_keys();
            run_to(&mut runner, 13);
            finger(&mut runner, true);
            if struck {
                run_to(&mut runner, 26);
                assert_eq!(held_on(&runner, PATTERN).len(), 1);
            } else {
                finger(&mut runner, false);
            }
            let toggle = |runner: &mut NativeRunner| match transport {
                true => play_key(runner),
                false => runner.press_launch(PauseLayer, PATTERN, false).unwrap(),
            };
            set_launch_at(&mut runner, Step);
            toggle(&mut runner);
            while !transport && !paused(&runner, PATTERN) {
                internal_pulses(&mut runner, 1);
            }
            if struck {
                finger(&mut runner, false);
            }
            assert_eq!(notes_of(&finger(&mut runner, true), PATTERN).len(), 1);
            toggle(&mut runner);
            let heard = notes_of(&pulse_by_pulse(&mut runner, 60), PATTERN);
            assert!(heard.is_empty(), "struck {struck}, transport {transport}");
            finger(&mut runner, false);
            assert!(held_on(&runner, PATTERN).is_empty());
        }
    }
}

/// A tap waiting for its step sounds no more once its key plays at once, and nothing hangs.
#[test]
fn a_waiting_tap_goes_when_its_key_plays_at_once() {
    let mut runner = quantized_keys();
    run_to(&mut runner, 13);
    finger(&mut runner, true);
    finger(&mut runner, false);
    set_menu_enum(&mut runner, "layers.3.build.keys.quantize", "immediate");
    assert_eq!(notes_of(&finger(&mut runner, true), PATTERN).len(), 1);
    let heard = notes_of(&pulse_by_pulse(&mut runner, 48), PATTERN);
    assert!(heard.is_empty(), "{heard:?}");
    finger(&mut runner, false);
    internal_pulses(&mut runner, 48);
    assert!(held_on(&runner, PATTERN).is_empty());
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
        "launch restart",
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
                "pause layer" => tap_and_land(&mut runner, PauseLayer, LOOPER),
                "launch restart" => tap_and_land(&mut runner, RestartLayer, LOOPER),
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

/// One step by hand of the layer in view.
fn step_by_hand(runner: &mut NativeRunner) {
    held(runner, "button_fn", |runner| {
        turn_main(runner, 1);
    });
}

/// Stopped, Restart Layer in the menu puts the line at its top, which forgets what it read last, so
/// the note a single step left sounding ends with it.
#[test]
fn restart_layer_while_stopped_ends_the_note_of_a_single_step() {
    let mut runner = band();
    step_by_hand(&mut runner);
    assert_eq!(held_on(&runner, SCAN).len(), 1);
    runner.restart_layer(SCAN).unwrap();
    assert_eq!(held_on(&runner, SCAN), Vec::<u8>::new());
}

/// Restart Layer on the Launch page ends the layer's notes at once too, as where it lands later.
#[test]
fn a_launch_restart_at_once_ends_the_note_of_a_single_step() {
    for stopped in [true, false] {
        let mut runner = band();
        if !stopped {
            press_play(&mut runner);
            run_to(&mut runner, 40);
            play_key(&mut runner);
        }
        step_by_hand(&mut runner);
        assert_eq!(held_on(&runner, SCAN).len(), 1, "stopped {stopped}");
        tap(&mut runner, RestartLayer, SCAN);
        assert_eq!(toast(&runner), "L1 restarted");
        assert_eq!(
            held_on(&runner, SCAN),
            Vec::<u8>::new(),
            "stopped {stopped}"
        );
    }
}

/// A note switches its own layer's scan off while the behavior is paused: no step of the layer
/// comes any more, and its notes end all the same.
#[test]
fn a_scan_a_note_switches_off_under_a_paused_behavior_ends_its_notes() {
    let mut runner = playing();
    run_to(&mut runner, 20);
    tap_and_land(&mut runner, PauseBehavior, SCAN);
    let mut off = number_binding("layers.0.link.scanMode", "Scan Mode", 0, 1, 1);
    off.kind = "enum".into();
    off.options = vec!["none".into()];
    runner.layers[SCAN].param_mods.slots_mut(ModulationAxis::X)[0] = Some(off);
    let now = runner.transport.current_ppqn_pulse;
    run_to(&mut runner, now + 24);
    assert_eq!(runner.layers[SCAN].link.scan_mode, ScanMode::None);
    assert!(paused(&runner, SCAN));
    assert_eq!(held_on(&runner, SCAN), Vec::<u8>::new());
}
