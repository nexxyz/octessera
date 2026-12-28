//! One rule for all that a behavior counts of its own steps, a loop, a pattern's Cycle, page turns and
//! an Interval, whatever the speed of a scan line over it: a new Step Rate, a restart from the Build menu
//! and a pick go on in time from the layer's own start. No scan setting moves it.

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
fn counting((id, key, cycle): (&str, &str, usize), scans: bool) -> NativeRunner {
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
    runner.refresh_all_layer_links();
    runner.rebuild_menu();
    press_play(&mut runner);
    runner
}

/// Where L5's count, within its `cycle`, and its line stand.
fn places(runner: &NativeRunner, cycle: usize) -> [usize; 2] {
    let engine = &runner.layers[LAYER].engine;
    let line = engine.interpretation_tick();
    let count = (0..200).find(|step| engine.world_stands_at(*step));
    [count.expect("a count") % cycle, line]
}

fn each_count(check: impl Fn((&str, &str, usize), bool, &str)) {
    for count in COUNTS {
        for scans in [false, true] {
            let case = format!("{} {}, scans {scans}", count.0, count.2);
            check(count, scans, &case);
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

/// A new Step Rate moves the count and a new Scan Unit the line, at once, to where it would be had it
/// run so since Play. The other runs on untouched.
#[test]
fn a_new_speed_moves_its_own_clock_and_leaves_the_other() {
    each_count(|count, scans, case| {
        let cycle = count.2;
        for (moved, sets_scan) in [(0, false), (1, true)] {
            if sets_scan && !scans {
                continue;
            }
            let case = format!("{case}, sets Scan Unit {sets_scan}");
            let mut runner = counting(count, scans);
            let mut twin = counting(count, scans);
            run_to(&mut runner, 20);
            speed_up(&mut runner, sets_scan);
            for one in [&mut runner, &mut twin] {
                run_to(one, 24 + 6 * 9);
            }
            let (ours, theirs) = (places(&runner, cycle), places(&twin, cycle));
            let within = if sets_scan { usize::MAX } else { cycle };
            assert_eq!(ours[moved], 14 % within, "{case}");
            if scans {
                assert_eq!(ours[1 - moved], theirs[1 - moved], "{case}: the other");
            }
            assert!(in_time(&runner, LAYER), "{case}");
        }
    });
}

#[test]
fn a_restart_and_a_pick_in_mid_bar_keep_every_count_in_time() {
    each_count(|count, scans, case| {
        let cycle = count.2;
        for picks in [false, true] {
            let mut runner = counting(count, scans);
            let mut twin = counting(count, scans);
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
            let [ours, theirs] = [&runner, &twin].map(|one| places(one, cycle)[0]);
            assert_eq!(ours, theirs, "{case}, picks {picks}");
            assert!(in_time(&runner, LAYER), "{case}, picks {picks}");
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

/// A new Scan Dir turns only the line, set in the menu or on the Launch page, also after Restart Scan:
/// every count goes on with an untouched one's.
#[test]
fn a_new_scan_dir_leaves_every_count_where_it_is() {
    each_count(|count, scans, case| {
        if !scans {
            return;
        }
        for (restarts, on_page) in [(false, false), (false, true), (true, false), (true, true)] {
            let [mut runner, mut twin] = [(); 2].map(|_| {
                let mut runner = counting(count, true);
                run_to(&mut runner, 130);
                if restarts {
                    tap(&mut runner, RestartScan, LAYER);
                    run_to(&mut runner, 200);
                }
                runner
            });
            if on_page {
                tap_column(&mut runner, 6, LAYER);
            } else {
                runner.catch_up_menu();
                set_menu_enum(&mut runner, "layers.4.link.scanDirection", "reverse");
            }
            for pulse in 200..400 {
                run_to(&mut runner, pulse);
                run_to(&mut twin, pulse);
                let [ours, theirs] = [&runner, &twin].map(|one| places(one, count.2)[0]);
                assert_eq!(ours, theirs, "{case}, page {on_page}, {pulse}");
            }
            let direction = runner.layers[LAYER].link.scan_direction;
            assert_eq!(direction, ScanDirection::Reverse);
        }
    });
}

/// With Advance on the pages are a sequence, which goes where the count does; at 0 the page is the
/// player's pick, which no change, sync or restart turns.
#[test]
fn only_advance_puts_a_page_elsewhere() {
    type Act = fn(&mut NativeRunner);
    let acts: [(&str, Act, u64, (usize, usize)); 5] = [
        ("Scan Unit", |r| speed_up(r, true), 192, (3, 1)),
        ("Restart Scan", |r| tap(r, RestartScan, LAYER), 192, (3, 1)),
        ("Restart", |r| tap(r, RestartLayer, LAYER), 192, (1, 1)),
        ("Sync", |r| tap(r, SyncLayer, LAYER), 192, (3, 1)),
        (
            "Restart Layer",
            |r| r.restart_layer(LAYER).unwrap(),
            132,
            (2, 1),
        ),
    ];
    for (advance, picked) in [(8, None), (0, Some((2, 1)))] {
        for (name, act, lands, sequenced) in acts {
            let mut runner = counting(("sequencer", "advanceSteps", advance), true);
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

/// Advance set to 0 on a paused Sequencer keeps the page in view.
#[test]
fn advance_at_zero_keeps_a_paused_page() {
    let mut runner = counting(("sequencer", "advanceSteps", 8), true);
    runner.catch_up_menu();
    set_menu_number(&mut runner, "layers.4.build.sequencer.pagesX", 4);
    run_to(&mut runner, 20);
    tap_and_land(&mut runner, PauseBehavior, LAYER);
    run_to(&mut runner, 220);
    runner.catch_up_menu();
    set_menu_number(&mut runner, "layers.4.build.sequencer.advanceSteps", 0);
    tap_and_land(&mut runner, PauseBehavior, LAYER);
    run_to(&mut runner, 300);
    assert_eq!(playing_page(&runner, LAYER), (1, 1));
}

/// A press on a paused pattern edits the page the grid shows, also over a Link change.
#[test]
fn a_press_on_a_paused_pattern_edits_the_page_in_view() {
    let [at_once, later] = [false, true].map(|later| {
        let mut runner = counting(("euclid", "cycleLength", 8), true);
        runner.select_active_layer(LAYER).unwrap();
        run_to(&mut runner, 130);
        tap_and_land(&mut runner, PauseBehavior, LAYER);
        if later {
            runner.catch_up_menu();
            set_menu_enum(&mut runner, "layers.4.link.scanUnit", "1/16");
            run_to(&mut runner, 292);
        }
        grid_tap(&mut runner, 5, 2);
        let state = runner.layers[LAYER].engine.serialized_state().unwrap();
        (place(&runner, LAYER).0, state["edits"].clone())
    });
    assert_eq!(at_once, later);
    assert_eq!(at_once.1.as_array().unwrap().len(), 1);
}
