//! The two clocks of a layer: Step Rate alone moves its behavior, Scan Unit alone moves its scan
//! line, which reads the tiles as they stand.

use super::change_at::picks::{default_rates, play_to, pulses, Clock, CLOCKS};
use super::midi_note_in::press_play;
use super::tempo_modulation::set_menu_enum;
use super::*;

const BAR: u32 = 96;

/// L1 is a Life blinker, no generation of which is like the one before, alone and scanning columns,
/// where every lit tile under the line sounds.
fn blinking(step_rate: &str, scan_unit: &str) -> NativeRunner {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    for layer in 1..runner.layers.len() {
        runner.select_layer_behavior(layer, "none").unwrap();
    }
    let lit = [26, 27, 28];
    let cells = (0..64).map(|tile| lit.contains(&tile)).collect::<Vec<_>>();
    let config = json!({ "cells": cells, "randomCellsPerTick": 0 });
    runner.select_layer_behavior(0, "life").unwrap();
    runner
        .replace_layer_engine_with_config(0, NativeBehavior::Life, config, None)
        .unwrap();
    runner.rebuild_menu();
    set_menu_enum(&mut runner, "layers.0.link.scanMode", "scanning");
    set_menu_enum(&mut runner, "layers.0.link.scanUnit", scan_unit);
    set_menu_enum(&mut runner, "algorithmStep", step_rate);
    scan_every_lit_step(&mut runner.layers[0].link);
    runner.refresh_all_layer_links();
    runner
}

fn tiles(runner: &NativeRunner) -> Vec<bool> {
    runner.layers[0].engine.model().unwrap().tiles
}

/// What L1 does over `bars` from Play: the pulses Life moves on, and each step of the line with its
/// pulse, its column and the generation it read, having played if that column had any lit.
fn played(runner: &mut NativeRunner, bars: u32) -> (Vec<u32>, Vec<(u32, usize, usize)>) {
    let (mut moves, mut reads) = (Vec::new(), Vec::new());
    let mut before = tiles(runner);
    let mut line = None;
    for pulse in 0..bars * BAR {
        let messages = match pulse {
            0 => press_play(runner),
            _ => internal_pulses(runner, 1),
        };
        let now = tiles(runner);
        if now != before {
            moves.push(pulse);
        }
        let column = runner.layers[0].engine.playing_scan_line().next().unwrap() % GRID_WIDTH;
        let notes = musical_note_ons(&messages).len();
        if line.replace(column) != Some(column) {
            let lit = (0..GRID_HEIGHT).any(|y| now[platform_core::grid_index(column, y)]);
            assert_eq!(notes > 0, lit, "column {column} at pulse {pulse}");
            reads.push((pulse, column, moves.len()));
        } else {
            assert_eq!(notes, 0, "between two steps of the line, at pulse {pulse}");
        }
        before = now;
    }
    (moves, reads)
}

/// Life moves once a bar while the line reads eight columns of it: each bar plays one generation, and
/// the new one stands when the first column of the next bar is read.
#[test]
fn life_moves_once_a_bar_while_the_line_reads_it_in_eighths() {
    let (moves, reads) = played(&mut blinking("1/1", "1/8"), 4);
    assert_eq!(moves, [0, BAR, 2 * BAR, 3 * BAR]);
    let expected = (0..32).map(|step| (step * 12, step as usize % 8, step as usize / 8 + 1));
    assert_eq!(reads, expected.collect::<Vec<_>>());
}

/// And the other way round: at 1/16 Life moves four times between two steps of a line at 1/4.
#[test]
fn life_moves_in_sixteenths_while_the_line_reads_it_in_quarters() {
    let (moves, reads) = played(&mut blinking("1/16", "1/4"), 4);
    assert_eq!(moves, (0..64).map(|step| step * 6).collect::<Vec<_>>());
    let expected = (0..16).map(|step| (step * 24, step as usize % 8, step as usize * 4 + 1));
    assert_eq!(reads, expected.collect::<Vec<_>>());
}

/// Worlds that count their steps, each its own way, with what they count in their settings.
const WORLDS: [(&str, &str, u32); 6] = [
    ("life", "randomTickInterval", 5),
    ("raindrops", "autoDropInterval", 7),
    ("euclid", "cycleLength", 12),
    ("sequencer", "advanceSteps", 3),
    ("looper", "lengthSteps", 5),
    ("bounce", "autoSpawnInterval", 4),
];

/// L1 as `world` at the default rates, 1/8 under a line at 1/16, or without one, as `at` has it.
fn counting(world: (&str, &str, u32), clock: Clock, scan: ScanMode, at: ChangeAt) -> NativeRunner {
    let (id, key, steps) = world;
    let mut runner = default_rates(clock, id, scan);
    let mut config = json!({ "pagesX": 3, "randomCellsPerTick": 2, "mode": "play" });
    config[key] = json!(steps);
    let page = |lit: usize| (0..64).map(|tile| tile % 5 == lit).collect::<Vec<_>>();
    let saved = match id {
        "looper" => Some(json!({
            "mode": "play", "lengthSteps": steps,
            "steps": [
                [{ "tile": 9, "kind": "press" }], [{ "tile": 9, "kind": "release" }],
                [{ "tile": 30, "kind": "press" }], [], [{ "tile": 30, "kind": "release" }],
            ],
        })),
        "sequencer" => Some(json!({
            "width": 8, "height": 8, "tiles": page(0), "pages": [
                { "x": 1, "y": 1, "tiles": page(0) }, { "x": 2, "y": 1, "tiles": page(1) },
                { "x": 3, "y": 1, "tiles": page(2) },
            ],
        })),
        _ => None,
    };
    runner.layers[0].seeded = true;
    runner.layers[0].link.change_at = at;
    let behavior = platform_core::get_native_behavior(id).unwrap();
    runner
        .replace_layer_engine_with_config(0, behavior, config.clone(), saved)
        .unwrap();
    runner.layers[0].behavior_config = config;
    runner.refresh_all_layer_links();
    runner.rebuild_menu();
    runner
}

/// Runs `edited` and `untouched` side by side for six bars, one edit every 70 pulses on the first,
/// and holds what `sees` shows of them against each other at every pulse.
fn assert_never_moves<T: PartialEq + std::fmt::Debug>(
    [mut edited, mut untouched]: [NativeRunner; 2],
    clock: Clock,
    edits: &[(&str, &str)],
    sees: impl Fn(&NativeRunner) -> T,
    case: &str,
) {
    let mut seen = Vec::new();
    for runner in [&mut edited, &mut untouched] {
        play_to(runner, clock, Some(27));
    }
    for pulse in 27..6 * BAR {
        if (pulse - 27) % 70 == 0 {
            if let Some((key, value)) = edits.get((pulse as usize - 27) / 70) {
                edited.catch_up_menu();
                set_menu_enum(&mut edited, key, value);
            }
        }
        for runner in [&mut edited, &mut untouched] {
            pulses(runner, clock, 1);
        }
        let [ours, theirs] = [&edited, &untouched].map(&sees);
        assert_eq!(ours, theirs, "{case}, pulse {pulse}");
        if seen.last() != Some(&ours) {
            seen.push(ours);
        }
    }
    assert!(seen.len() > 2, "{case}: it moves on");
}

/// A scanned world, whatever is done to its scan, shows at every pulse what it would show with no scan
/// at all.
#[test]
fn no_scan_setting_moves_the_world() {
    let edits = [
        ("layers.0.link.scanUnit", "1/32T"),
        ("layers.0.link.scanDirection", "reverse"),
        ("layers.0.link.scanSections", "2"),
        ("layers.0.link.scanAxis", "rows"),
        ("layers.0.link.scanUnit", "1/1"),
        ("layers.0.link.scanMode", "none"),
        ("layers.0.link.scanMode", "scanning"),
    ];
    for clock in CLOCKS {
        for world in WORLDS {
            for at in ChangeAt::ALL {
                let pair = [ScanMode::Scanning, ScanMode::None]
                    .map(|scan| counting(world, clock, scan, at));
                let case = format!("{clock:?}, {}, {at:?}", world.0);
                assert_never_moves(pair, clock, &edits, tiles, &case);
            }
        }
    }
}

/// The line stands at every pulse where it does over a world whose Step Rate nobody touched.
#[test]
fn no_step_rate_moves_the_line() {
    let edits = ["1/1", "1/32T", "1/4T", "1/2", "1/16"].map(|rate| ("algorithmStep", rate));
    let line = |runner: &NativeRunner| {
        let line = runner.layers[0].engine.playing_scan_line();
        (
            line.collect::<Vec<_>>(),
            runner.transport.layer_clocks[0].line,
        )
    };
    for clock in CLOCKS {
        for world in WORLDS {
            for at in ChangeAt::ALL {
                let pair = [(); 2].map(|_| counting(world, clock, ScanMode::Scanning, at));
                let case = format!("{clock:?}, {}, {at:?}", world.0);
                assert_never_moves(pair, clock, &edits, line, &case);
            }
        }
    }
}

/// Several pulses in one read play the steps of both clocks in the order they fall.
#[test]
fn a_read_of_several_pulses_plays_both_clocks_as_one_pulse_at_a_time() {
    for world in WORLDS {
        for (rate, unit) in [("1/16", "1/4"), ("1/4T", "1/16"), ("1/32T", "1/32")] {
            let heard = |read: u32| {
                let mut runner = counting(world, Clock::Swung, ScanMode::Scanning, ChangeAt::Bar);
                runner.layers[0].link.scan_unit = unit.into();
                scan_every_lit_step(&mut runner.layers[0].link);
                runner.refresh_all_layer_links();
                set_menu_enum(&mut runner, "algorithmStep", rate);
                let mut notes = musical_note_ons(&press_play(&mut runner));
                for _ in 0..4 * BAR / read {
                    notes.extend(musical_note_ons(&internal_pulses(&mut runner, read)));
                }
                (notes, tiles(&runner), runner.transport.layer_clocks[0])
            };
            assert_eq!(heard(1), heard(8), "{}, {rate} under {unit}", world.0);
        }
    }
}

/// Freeze Grid stops the world while the line reads on as before, and Pause Layer both; let go, each is
/// where it would have been.
#[test]
fn a_frozen_world_is_read_on_and_a_paused_layer_counts_both_clocks() {
    for at in [ChangeAt::Beat, ChangeAt::Bar] {
        for freezes in [true, false] {
            let [mut runner, mut twin] =
                [(); 2].map(|_| counting(WORLDS[3], Clock::Internal, ScanMode::Scanning, at));
            for one in [&mut runner, &mut twin] {
                play_to(one, Clock::Internal, Some(30));
            }
            let state = &mut runner.play_live.launch[0];
            (state.frozen, state.paused) = (freezes, !freezes);
            let stood = tiles(&runner);
            let line = |one: &NativeRunner| one.layers[0].engine.playing_scan_line().next();
            let mut same_line = 0;
            for _ in 0..150 {
                internal_pulses(&mut runner, 1);
                internal_pulses(&mut twin, 1);
                assert_eq!(tiles(&runner), stood);
                same_line += usize::from(line(&runner) == line(&twin));
            }
            assert_eq!(same_line == 150, freezes, "{at:?}");
            let state = &mut runner.play_live.launch[0];
            (state.frozen, state.paused) = (false, false);
            runner.layers[0].engine.catch_up();
            internal_pulses(&mut runner, 12);
            internal_pulses(&mut twin, 12);
            assert_eq!(tiles(&runner), tiles(&twin), "{at:?}, freezes {freezes}");
            assert_eq!(line(&runner), line(&twin), "{at:?}, freezes {freezes}");
        }
    }
}

/// Turning Main with Fn held, stopped, moves the world by one step and the line by one, at any speeds.
#[test]
fn a_single_step_moves_the_world_and_the_line_by_one_each() {
    let mut runner = blinking("1/1", "1/8");
    let mut before = tiles(&runner);
    for step in 0..20 {
        device_input(&mut runner, json!({ "type": "button_fn", "pressed": true }));
        let turn = json!({ "type": "encoder_turn", "delta": 1, "id": "main" });
        device_input(&mut runner, turn);
        device_input(
            &mut runner,
            json!({ "type": "button_fn", "pressed": false }),
        );
        let now = tiles(&runner);
        assert_ne!(now, before, "step {step}");
        let column = runner.layers[0].engine.playing_scan_line().next().unwrap() % GRID_WIDTH;
        assert_eq!(column, step % GRID_WIDTH);
        before = now;
    }
}
