//! The ping-pong Scan Dir: in step with the bar, both ends played twice.

use super::*;
use crate::native_runner::tests::scan_events::{scan_runner, set_actions, step};

/// A ping-pong runs each section out and back, both ends twice: with 1, 2, 4 and 8 sections every
/// way out and every way back starts with the bar the other layer starts, bar after bar.
#[test]
fn a_ping_pong_starts_every_pass_with_the_bar() {
    for sections in [1, 2, 4, 8_usize] {
        let mut runner = two_scans();
        runner.layers[0].link.scan_sections = sections as u8;
        runner.rebuild_menu();
        set_direction(&mut runner, PingPong);
        press_play(&mut runner);
        for step in 0..4 * PASS * sections {
            let (bar, along) = (step / PASS, step % PASS);
            let back = bar % 2 == 1;
            let expected = if back { PASS - 1 - along } else { along };
            let tiles = line(&runner, 0);
            let case = format!("{sections} sections, step {step}");
            assert_eq!(column(&runner, 0), expected, "{case}");
            assert_eq!(column(&runner, 1), along, "{case}");
            assert_eq!(tiles.len(), GRID_HEIGHT / sections, "{case}");
            assert_eq!(
                tiles[0] / GRID_WIDTH,
                bar / 2 % sections * (GRID_HEIGHT / sections),
                "{case}"
            );
            internal_pulses(&mut runner, STEP);
        }
    }
}

const ON_OFF: [TriggerAction; 3] = [
    TriggerAction::NoteOn,
    TriggerAction::None,
    TriggerAction::NoteOff,
];

/// A lit end tile's second play is Stays On, as two lit tiles next to each other are: its note
/// holds on for the second step, or sounds again when Stays On plays a note, and always ends.
#[test]
fn a_lit_end_tile_stays_on_for_its_second_play() {
    let mut on_hold_off = ON_OFF;
    on_hold_off[1] = TriggerAction::NoteOn;
    for (actions, second) in [(ON_OFF, 0), (on_hold_off, 1)] {
        for lanes in ScanLanes::ALL {
            let mut runner = scan_runner("hold", &[7]);
            runner.layers[0].link.scan_lanes = lanes;
            runner.rebuild_menu();
            set_direction(&mut runner, PingPong);
            set_actions(&mut runner, 0, actions);
            press_play(&mut runner);
            let played = (0..4 * PASS + 2)
                .map(|_| {
                    let words = step(&mut runner);
                    let count = |sign| words.iter().filter(|word| word.starts_with(sign)).count();
                    (count('+'), count('-'), runner.held_keys.held_count())
                })
                .collect::<Vec<_>>();
            for lap in 0..2 {
                let end = lap * 2 * PASS + PASS - 2;
                assert_eq!((played[end].0, played[end].2), (1, 1), "{played:?}");
                assert_eq!(
                    (played[end + 1].0, played[end + 1].2),
                    (second, 1),
                    "{played:?}"
                );
                assert_eq!((played[end + 2].1, played[end + 2].2), (1, 0), "{played:?}");
            }
        }
    }
}
