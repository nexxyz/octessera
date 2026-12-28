//! One rule for all that a behavior counts of its own steps, a loop, a pattern's Cycle, page turns and
//! an Interval, whatever the speed of a scan line over it: at Beat and Bar a new Step Rate, a restart
//! and a pick join in time; at Step a new rate leaves it going, and a restart or a pick starts it over.
//! No scan setting moves it.

use super::*;

/// The steps after which each count comes round, some of which fill a bar of 8 and some not.
const COUNTS: [(&str, &str, usize); 8] = [
    ("looper", "lengthSteps", 5),
    ("looper", "lengthSteps", 16),
    ("euclid", "cycleLength", 8),
    ("breaks", "cycleLength", 12),
    ("sequencer", "advanceSteps", 3),
    ("sequencer", "advanceSteps", 8),
    ("raindrops", "autoDropInterval", 7),
    ("life", "randomTickInterval", 8),
];

const LAYER: usize = PAGES;

/// L5 with `id`, whose `key` is `cycle`, at 1/8, playing, under a slower line if it `scans`.
fn counting((id, key, cycle): (&str, &str, usize), scans: bool, at: ChangeAt) -> NativeRunner {
    let mut runner = band();
    runner.select_layer_behavior(LAYER, id).unwrap();
    let mut config = json!({ "pagesX": 2, "randomCellsPerTick": 1 });
    config[key] = json!(cycle);
    let behavior = platform_core::get_native_behavior(id).unwrap();
    runner
        .replace_layer_engine_with_config(LAYER, behavior, config.clone(), None)
        .unwrap();
    runner.layers[LAYER].behavior_config = config;
    let link = &mut runner.layers[LAYER].link;
    link.scan_mode = if scans {
        ScanMode::Scanning
    } else {
        ScanMode::None
    };
    link.scan_unit = "1/4T".into();
    link.change_at = at;
    runner.refresh_all_layer_links();
    runner.rebuild_menu();
    press_play(&mut runner);
    runner
}

/// Where L5's count, within its `cycle`, and its line stand.
fn places(runner: &NativeRunner, cycle: usize) -> [usize; 2] {
    let engine = &runner.layers[LAYER].engine;
    let line = engine.interpretation_tick();
    let count = (0..200).find(|step| engine.stands_at(*step, line));
    [count.expect("a count") % cycle, line]
}

fn each_count(check: impl Fn((&str, &str, usize), bool, ChangeAt, &str)) {
    for count in COUNTS {
        for scans in [false, true] {
            for at in ChangeAt::ALL {
                let case = format!("{} {}, scans {scans}, {at:?}", count.0, count.2);
                check(count, scans, at, &case);
            }
        }
    }
}

fn speed_up(runner: &mut NativeRunner, scans: bool) {
    let key = match scans {
        true => "layers.4.link.scanUnit",
        false => "layers.4.algorithmStep",
    };
    runner.catch_up_menu();
    set_menu_enum(runner, key, "1/16");
}

/// A new Step Rate moves the count and a new Scan Unit the line: at Beat and Bar to where it would be
/// had it run so since Play, at Step on from where it is. The other runs on untouched.
#[test]
fn a_new_speed_moves_its_own_clock_and_leaves_the_other() {
    each_count(|count, scans, at, case| {
        let cycle = count.2;
        for (moved, sets_scan) in [(0, false), (1, true)] {
            if sets_scan && !scans {
                continue;
            }
            let case = format!("{case}, sets Scan Unit {sets_scan}");
            let mut runner = counting(count, scans, at);
            let mut twin = counting(count, scans, at);
            run_to(&mut runner, 20);
            let before = places(&runner, cycle)[moved];
            speed_up(&mut runner, sets_scan);
            let landing = if at == Bar { 96 } else { 24 };
            for one in [&mut runner, &mut twin] {
                run_to(one, landing + 6 * 9);
            }
            let (ours, theirs) = (places(&runner, cycle), places(&twin, cycle));
            let stood = if at == Step {
                before
            } else {
                landing as usize / 6
            };
            let within = if sets_scan { usize::MAX } else { cycle };
            assert_eq!(ours[moved], (stood + 10) % within, "{case}");
            if scans {
                assert_eq!(ours[1 - moved], theirs[1 - moved], "{case}: the other");
            }
            assert!(at == Step || runner.layer_is_in_time(LAYER), "{case}");
        }
    });
}

#[test]
fn a_restart_and_a_pick_in_mid_bar_keep_every_count_in_time_but_at_step() {
    each_count(|count, scans, at, case| {
        let cycle = count.2;
        for picks in [false, true] {
            let mut runner = counting(count, scans, at);
            let mut twin = counting(count, scans, at);
            run_to(&mut runner, 130);
            if picks {
                runner.catch_up_menu();
                runner.select_layer_behavior(LAYER, "ink").unwrap();
                runner.catch_up_menu();
                runner.select_layer_behavior(LAYER, count.0).unwrap();
            } else {
                runner.restart_layer(LAYER).unwrap();
            }
            run_to(&mut runner, 132);
            run_to(&mut twin, 132);
            let expected = match at {
                Step => 1 % cycle,
                Beat | Bar => places(&twin, cycle)[0],
            };
            assert_eq!(places(&runner, cycle)[0], expected, "{case}, picks {picks}");
            assert_eq!(runner.layer_is_in_time(LAYER) || picks, at != Step || picks);
            assert_eq!(
                runner.transport.layer_clocks[LAYER].behavior.pulses,
                twin.transport.layer_clocks[LAYER].behavior.pulses
            );
        }
    });
}

/// A loop of 32 steps, its one press on the first: at 1/8 it takes four bars, and set to 1/16 in the
/// first it goes on from its middle on the next bar, as one at 1/16 since Play.
#[test]
fn a_loop_at_a_new_step_rate_goes_on_in_time() {
    let mut runner = band();
    let mut steps = vec![json!([]); 32];
    steps[0] = json!([{ "tile": 3, "kind": "press" }]);
    steps[1] = json!([{ "tile": 3, "kind": "release" }]);
    let config = json!({ "mode": "play", "lengthSteps": 32 });
    let state = json!({ "mode": "play", "lengthSteps": 32, "steps": steps });
    runner
        .replace_layer_engine_with_config(LOOPER, NativeBehavior::Looper, config, Some(state))
        .unwrap();
    runner.transport.layer_algorithm_step_pulses[LOOPER] = 12;
    press_play(&mut runner);
    run_to(&mut runner, 40);
    runner.catch_up_menu();
    set_menu_enum(&mut runner, "layers.2.algorithmStep", "1/16");
    let mut strikes = Vec::new();
    while runner.transport.current_ppqn_pulse < 400 {
        let heard = internal_pulses(&mut runner, 1);
        if !notes_of(&heard, LOOPER).is_empty() {
            strikes.push(runner.transport.current_ppqn_pulse);
        }
    }
    assert_eq!(strikes, [192, 384]);
}

/// A new Scan Dir turns only the line: a loop or a pattern longer than the bar it lands on goes on
/// with an untouched one's.
#[test]
fn a_new_scan_dir_leaves_every_count_where_it_is() {
    for count in [("looper", "lengthSteps", 64), ("euclid", "cycleLength", 32)] {
        for at in [Beat, Bar] {
            let mut runner = counting(count, true, at);
            let mut twin = counting(count, true, at);
            run_to(&mut runner, 130);
            runner.catch_up_menu();
            set_menu_enum(&mut runner, "layers.4.link.scanDirection", "reverse");
            run_to(&mut twin, 130);
            for pulse in 130..400 {
                internal_pulses(&mut runner, 1);
                internal_pulses(&mut twin, 1);
                let [ours, theirs] = [&runner, &twin].map(|one| places(one, count.2)[0]);
                assert_eq!(ours, theirs, "{}, {at:?}, {pulse}", count.0);
            }
            let direction = runner.layers[LAYER].link.scan_direction;
            assert_eq!(direction, ScanDirection::Reverse);
        }
    }
}

/// A count set off at `step` comes back in time with Change At on Beat or Bar, scanning or not.
#[test]
fn leaving_step_puts_every_count_in_time() {
    each_count(|count, scans, at, case| {
        if at == Step {
            return;
        }
        let mut runner = counting(count, scans, Step);
        run_to(&mut runner, 20);
        runner.restart_layer(LAYER).unwrap();
        run_to(&mut runner, 30);
        assert!(!runner.layer_is_in_time(LAYER), "{case}");
        runner.catch_up_menu();
        set_menu_enum(&mut runner, "layers.4.link.changeAt", at.wire_name());
        run_to(&mut runner, 96);
        assert!(runner.layer_is_in_time(LAYER), "{case}");
    });
}

/// After Restart Scan a new Scan Dir still turns only the line.
#[test]
fn a_new_scan_dir_after_restart_scan_leaves_every_count_where_it_is() {
    each_count(|count, scans, at, case| {
        if at == Step || !scans {
            return;
        }
        let [mut runner, mut twin] = [(); 2].map(|_| {
            let mut runner = counting(count, true, at);
            set_launch_at(&mut runner, Bar);
            run_to(&mut runner, 370);
            tap(&mut runner, RestartScan, LAYER);
            run_to(&mut runner, 500);
            runner
        });
        runner.catch_up_menu();
        set_menu_enum(&mut runner, "layers.4.link.scanDirection", "reverse");
        run_to(&mut runner, 600);
        run_to(&mut twin, 600);
        let [ours, theirs] = [&runner, &twin].map(|one| places(one, count.2)[0]);
        assert_eq!(ours, theirs, "{case}");
    });
}

/// With Advance on the pages are a sequence, which goes where the count does; at 0 the page is the
/// player's pick, which no change, sync, restart or launch turns.
#[test]
fn only_advance_puts_a_page_elsewhere() {
    type Act = fn(&mut NativeRunner);
    let acts: [(&str, Act, u64, (usize, usize)); 5] = [
        ("Scan Unit", |r| speed_up(r, true), 192, (3, 1)),
        ("Restart Scan", |r| tap(r, RestartScan, LAYER), 192, (1, 1)),
        ("Launch Layer", |r| tap(r, Launch, LAYER), 192, (1, 1)),
        ("Sync Layer", |r| tap(r, Sync, LAYER), 192, (3, 1)),
        (
            "Restart Layer",
            |r| r.restart_layer(LAYER).unwrap(),
            132,
            (2, 1),
        ),
    ];
    for (advance, picked) in [(8, None), (0, Some((2, 1)))] {
        for (name, act, lands, sequenced) in acts {
            let mut runner = counting(("sequencer", "advanceSteps", advance), true, Bar);
            set_launch_at(&mut runner, Bar);
            runner.catch_up_menu();
            set_menu_number(&mut runner, "layers.4.build.sequencer.pagesX", 4);
            if picked.is_some() {
                set_menu_number(&mut runner, "layers.4.build.sequencer.pageX", 2);
            }
            run_to(&mut runner, 130);
            let page = |one: &NativeRunner| playing_page(one, LAYER);
            assert_eq!(page(&runner), (2, 1), "{name}, Advance {advance}");
            runner.catch_up_menu();
            act(&mut runner);
            assert_eq!(
                page(&runner),
                (2, 1),
                "{name}, Advance {advance}: no jump yet"
            );
            run_to(&mut runner, lands);
            let expected = picked.unwrap_or(sequenced);
            assert_eq!(page(&runner), expected, "{name}, Advance {advance}");
        }
    }
}

/// Advance set to 0 keeps the page in view, also where turns had come due on a frozen layer.
#[test]
fn advance_at_zero_drops_a_turn_that_waits() {
    let mut runner = counting(("sequencer", "advanceSteps", 8), true, Bar);
    runner.catch_up_menu();
    set_menu_number(&mut runner, "layers.4.build.sequencer.pagesX", 4);
    run_to(&mut runner, 20);
    stop_at_once(&mut runner, Freeze, LAYER);
    run_to(&mut runner, 220);
    runner.catch_up_menu();
    set_menu_number(&mut runner, "layers.4.build.sequencer.advanceSteps", 0);
    stop_at_once(&mut runner, Freeze, LAYER);
    run_to(&mut runner, 300);
    assert_eq!(playing_page(&runner, LAYER), (1, 1));
}

/// A press on a frozen pattern edits the page the grid shows, wherever the count has gone since,
/// also over a Link change.
#[test]
fn a_press_on_a_frozen_pattern_edits_the_page_in_view() {
    let [at_once, later] = [false, true].map(|later| {
        let mut runner = counting(("euclid", "cycleLength", 8), true, Bar);
        runner.select_active_layer(LAYER).unwrap();
        run_to(&mut runner, 130);
        stop_at_once(&mut runner, Freeze, LAYER);
        if later {
            runner.catch_up_menu();
            set_menu_enum(&mut runner, "layers.4.link.scanUnit", "1/16");
            run_to(&mut runner, 292);
            assert_eq!(runner.layers[LAYER].link.scan_unit, "1/16");
        }
        grid_tap(&mut runner, 5, 2);
        let state = runner.layers[LAYER].engine.serialized_state().unwrap();
        (place(&runner, LAYER).0, state["edits"].clone())
    });
    assert_eq!(at_once, later);
    assert_eq!(at_once.1.as_array().unwrap().len(), 1);
}

/// The Sequencer's pages edited while the layer is paused or frozen take effect on its count as
/// they do while it plays: let go, it shows the page a twin edited alike and never stopped shows.
#[test]
fn a_page_edit_on_a_still_sequencer_keeps_its_place() {
    let edits = [
        ("pagesX", 4),
        ("pagesX", 2),
        ("pagesX", 1),
        ("pagesY", 2),
        ("pageX", 1),
    ];
    for (row, value) in edits {
        for scans in [false, true] {
            for still in [Pause, Freeze] {
                let mut runner = counting(("sequencer", "advanceSteps", 2), scans, Bar);
                let mut twin = counting(("sequencer", "advanceSteps", 2), scans, Bar);
                for runner in [&mut runner, &mut twin] {
                    set_menu_number(runner, "layers.4.build.sequencer.pagesX", 3);
                }
                let page = |runner: &NativeRunner| playing_page(runner, LAYER);
                run_to(&mut runner, 26);
                stop_at_once(&mut runner, still, LAYER);
                assert_eq!(page(&runner), (2, 1));
                run_to(&mut runner, 130);
                run_to(&mut twin, 130);
                assert_eq!(page(&twin), (3, 1));
                for runner in [&mut runner, &mut twin] {
                    runner.catch_up_menu();
                    let edit = [(row.to_string(), json!(value))];
                    runner
                        .apply_layer_behavior_config_deltas(LAYER, &edit)
                        .unwrap();
                }
                let shown = runner.layers[LAYER].behavior_config[row].clone();
                assert_eq!(shown, json!(value), "{row}");
                run_to(&mut runner, 190);
                stop_at_once(&mut runner, still, LAYER);
                let now = runner.transport.current_ppqn_pulse;
                run_to(&mut twin, now);
                for pulse in 0..200 {
                    let case = format!("{row} {value}, scans {scans}, {still:?}, {pulse}");
                    assert_eq!(page(&runner), page(&twin), "{case}");
                    internal_pulses(&mut runner, 1);
                    internal_pulses(&mut twin, 1);
                }
            }
        }
    }
}
