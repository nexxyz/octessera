//! Where presses and releases just before and after a jump of the loop are recorded: a landing, a
//! Launch Layer, a Restart Layer, a Sync Layer, a MIDI Start and Stop.

use super::loop_recording::{recorded, recording, touch};
use super::*;

/// Gets a loop of 32 steps, a step every 6 pulses, ready to jump at the bar at pulse 96, or at once
/// just before it.
fn before_jump(jump: &str) -> NativeRunner {
    let mut runner = recording(32);
    runner.test_set_midi_enabled(true);
    runner.midi.respond_to_start_stop = true;
    runner.layers[LOOPER].link.change_at = if jump == "restart at step" { Step } else { Bar };
    run_to(&mut runner, 40);
    match jump {
        "landing" => {
            runner.catch_up_menu();
            set_menu_enum(&mut runner, "algorithmStep", "1/8");
        }
        "launch" => tap(&mut runner, Launch, LOOPER),
        "sync" => {
            set_launch_at(&mut runner, Step);
            tap(&mut runner, Launch, LOOPER);
            run_to(&mut runner, 50);
            set_launch_at(&mut runner, Bar);
            tap(&mut runner, Sync, LOOPER);
        }
        _ => {}
    }
    runner
}

/// Jumps the loop at once where it does not by itself on the bar.
fn jump_now(runner: &mut NativeRunner, jump: &str) {
    match jump {
        "restart at step" | "restart at bar" => runner.restart_layer(LOOPER).unwrap(),
        "midi start" => {
            runner.send(HostMessage::MidiRealtimeStart).unwrap();
            assert_eq!(runner.transport.current_ppqn_pulse, 0);
        }
        "external start" => {
            runner.transport.sync_source = SyncSource::External;
            runner.send(HostMessage::MidiRealtimeStart).unwrap();
            assert!(runner.transport.awaiting_external_downbeat);
        }
        "stop" => {
            held(runner, "button_shift", play_key);
            assert_eq!(runner.transport.transport, RuntimeTransportState::Stopped);
        }
        _ => {}
    }
}

/// The step the loop stood before at the jump, and the one it goes on with.
fn steps_of(jump: &str) -> [usize; 2] {
    match jump {
        "landing" => [16, 8],
        "sync" => [9, 16],
        "restart at bar" => [16, 16],
        _ => [16, 0],
    }
}

const JUMPS: [&str; 8] = [
    "landing",
    "launch",
    "sync",
    "restart at step",
    "restart at bar",
    "midi start",
    "external start",
    "stop",
];

/// A press that sounded before the loop's last half step stays where it is with its release, also
/// one let go just ahead of the jump or after it.
#[test]
fn a_press_before_the_jump_keeps_its_length() {
    for jump in JUMPS {
        let [from, _] = steps_of(jump);
        for (press, release, length) in [(84, 93, 2), (84, 86, 1), (90, 91, 1), (84, 98, 2)] {
            let case = format!("{jump}: {press} to {release}");
            let mut runner = before_jump(jump);
            run_to(&mut runner, press);
            touch(&mut runner, "grid_press");
            run_to(&mut runner, release.min(94));
            if release < 94 {
                touch(&mut runner, "grid_release");
                run_to(&mut runner, 94);
            }
            jump_now(&mut runner, jump);
            if !["midi start", "external start", "stop"].contains(&jump) {
                internal_pulses(&mut runner, 4);
            }
            if release > 94 {
                touch(&mut runner, "grid_release");
            }
            let at = from - (96 - press as usize) / 6;
            let expected = [vec![at], vec![at + length]];
            assert_eq!(recorded(&runner), expected, "{case}");
        }
    }
}

/// A press just ahead of the jump sounded for the step the loop goes on with, so it is recorded
/// there with its release, wherever that comes, and not struck again; one before it on the same
/// tile stays with its own release. At Stop nothing goes on, so it stays on its step.
#[test]
fn a_press_ahead_of_the_jump_goes_with_it() {
    for jump in JUMPS {
        let [from, to] = steps_of(jump);
        let to = if jump == "stop" { from } else { to };
        for (early, released_before) in [(false, false), (false, true), (true, false), (true, true)]
        {
            let case =
                format!("{jump}, a press before it {early}, let go before {released_before}");
            let mut runner = before_jump(jump);
            let [mut presses, mut releases] = [vec![to], vec![to + 1]];
            if early {
                run_to(&mut runner, 84);
                touch(&mut runner, "grid_press");
                run_to(&mut runner, 93);
                touch(&mut runner, "grid_release");
                presses.push(from - 2);
                releases.push(from);
            }
            run_to(&mut runner, 93);
            touch(&mut runner, "grid_press");
            if released_before {
                touch(&mut runner, "grid_release");
            }
            run_to(&mut runner, 94);
            jump_now(&mut runner, jump);
            if !["midi start", "external start", "stop"].contains(&jump) {
                let heard = internal_pulses(&mut runner, 4);
                assert!(notes_of(&heard, LOOPER).is_empty(), "{case}: struck again");
            }
            if !released_before {
                touch(&mut runner, "grid_release");
            }
            presses.sort_unstable();
            releases.sort_unstable();
            assert_eq!(recorded(&runner), [presses, releases], "{case}");
            if ["external start", "stop"].contains(&jump) {
                continue;
            }
            let heard = internal_pulses(&mut runner, 24);
            assert!(notes_of(&heard, LOOPER).is_empty(), "{case}: struck again");
            assert!(held_on(&runner, LOOPER).is_empty(), "{case}: hangs");
        }
    }
}
