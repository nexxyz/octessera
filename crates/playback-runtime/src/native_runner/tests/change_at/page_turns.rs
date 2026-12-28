//! A Sequencer's Advance counts the layer's steps from where Change At lands them, or with its line.

use super::picks::{default_rates, play_to, pulses, Clock};
use super::*;

pub(super) fn turn_two_pages(runner: &mut NativeRunner) {
    turn_row(runner, "layers.0.build.sequencer.pagesX", 1);
    set_menu_number(runner, "layers.0.build.sequencer.advanceSteps", PASS as i32);
}

pub(super) fn page(runner: &NativeRunner) -> Value {
    runner.serialized_state_for_layer(0).unwrap()["pageX"].clone()
}

/// Plays three passes and checks that L1 turns its page three times, each on the first column of
/// `layer`'s pass.
pub(super) fn assert_page_turns_at_first_columns_of(
    runner: &mut NativeRunner,
    layer: usize,
    case: &str,
) {
    let mut shown = page(runner);
    let mut turns = 0;
    for _ in 0..3 * PASS {
        internal_pulses(runner, STEP);
        let now = page(runner);
        if now != shown {
            turns += 1;
            assert_eq!(column(runner, layer), 0, "{case}");
        }
        shown = now;
    }
    assert_eq!(turns, 3, "{case}");
}

/// Advance 8 turns the page with every bar in each Scan Dir, also after a change of it.
#[test]
fn advance_turns_the_page_with_the_bar_in_every_scan_dir() {
    for from in ScanDirection::ALL {
        for to in ScanDirection::ALL {
            let mut runner = two_scans();
            turn_two_pages(&mut runner);
            set_direction(&mut runner, from);
            press_play(&mut runner);
            internal_pulses(&mut runner, 5 * STEP);
            set_direction(&mut runner, to);
            assert_page_turns_at_first_columns_of(&mut runner, 1, &format!("{from:?} to {to:?}"));
        }
    }
}

/// A new Step Rate counts the page turns from the beat or bar it lands on, so they stay on the
/// layer's bar and Restart Layer moves none of them. The turn due where it lands still comes.
#[test]
fn a_waited_step_rate_keeps_the_page_turns_on_the_bar() {
    for restart in [false, true] {
        for (advance, expected) in [(16, vec![192, 288, 384]), (8, vec![96, 144, 192, 240, 288])] {
            let clock = Clock::Internal;
            let mut runner = default_rates(clock, "sequencer", ScanMode::None);
            turn_row(&mut runner, "layers.0.build.sequencer.pagesX", 1);
            set_menu_number(
                &mut runner,
                "layers.0.build.sequencer.advanceSteps",
                advance,
            );
            play_to(&mut runner, clock, Some(27));
            set_menu_enum(&mut runner, "algorithmStep", "1/16");
            let mut turns = Vec::new();
            let mut shown = page(&runner);
            for pulse in 28..=*expected.last().unwrap() {
                if restart && pulse == 130 {
                    shift_back(&mut runner);
                    shown = page(&runner);
                }
                pulses(&mut runner, clock, 1);
                let now = page(&runner);
                if now != shown {
                    turns.push(pulse);
                }
                shown = now;
            }
            assert_eq!(turns, expected, "Advance {advance}, restarted: {restart}");
        }
    }
}

/// At `step` a restart starts the page count over with the line, while a turned line leaves it going.
#[test]
fn at_step_a_restart_starts_the_page_count_over_and_a_turned_line_does_not() {
    let mut runner = two_scans();
    turn_two_pages(&mut runner);
    set_change_at(&mut runner, Step);
    press_play(&mut runner);
    internal_pulses(&mut runner, 5 * STEP);
    shift_back(&mut runner);
    internal_pulses(&mut runner, STEP);
    assert_eq!(column(&runner, 0), 0);
    assert_page_turns_at_first_columns_of(&mut runner, 0, "restarted");

    internal_pulses(&mut runner, 3 * STEP);
    let count = |runner: &NativeRunner| {
        let state = runner.serialized_state_for_layer(0).unwrap();
        state["tickCounter"].as_u64().unwrap() as usize
    };
    let before = count(&runner);
    set_direction(&mut runner, Reverse);
    let mut shown = page(&runner);
    for step in 1..=2 * PASS {
        internal_pulses(&mut runner, STEP);
        assert_eq!(count(&runner), before + step);
        let now = page(&runner);
        assert_eq!(now != shown, (before + step) % PASS == 1, "turned round");
        shown = now;
    }
}
