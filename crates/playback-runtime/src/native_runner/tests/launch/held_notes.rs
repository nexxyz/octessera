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
        let heard = internal_pulses(&mut runner, 200);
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
        let heard = internal_pulses(&mut runner, 100);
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
