//! One rule for all that a behavior counts of its layer's steps, a loop, a pattern's Cycle, page
//! turns and an Interval: a Link change at Beat or Bar starts it over there, one at Step leaves it
//! going, and a restart or a pick joins in time at Beat and Bar and starts over at Step.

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

/// L5 with `id`, whose `key` is `cycle`, at 1/8, playing.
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
    link.scan_unit = "1/8".into();
    link.change_at = at;
    runner.refresh_all_layer_links();
    runner.rebuild_menu();
    press_play(&mut runner);
    runner
}

/// The steps L5's line and count have played, both alike, within the count's `cycle`.
fn played(runner: &NativeRunner, cycle: usize) -> usize {
    let engine = &runner.layers[LAYER].engine;
    let step = (0..200).find(|step| engine.stands_at(*step));
    step.expect("the line and the count go together") % cycle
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

#[test]
fn a_link_change_starts_every_count_over_at_beat_and_bar_and_leaves_it_going_at_step() {
    each_count(|count, scans, at, case| {
        let cycle = count.2;
        let mut runner = counting(count, scans, at);
        let mut twin = counting(count, scans, at);
        run_to(&mut runner, 20);
        speed_up(&mut runner, scans);
        if at == Step {
            let before = played(&runner, cycle);
            run_to(&mut runner, 24 + 6 * 9);
            assert_eq!(played(&runner, cycle), (before + 10) % cycle, "{case}");
            return;
        }
        let landing = if at == Beat { 24 } else { 96 };
        run_to(&mut runner, landing);
        run_to(&mut twin, landing);
        assert_eq!(played(&runner, cycle), 1 % cycle, "{case}");
        if ["euclid", "sequencer"].contains(&count.0) {
            assert_eq!(
                place(&runner, LAYER).0,
                place(&twin, LAYER).0,
                "{case}: the page in view stays"
            );
        }
        run_to(&mut runner, landing + 6 * 9);
        assert_eq!(played(&runner, cycle), 10 % cycle, "{case}");
        if scans {
            assert_eq!(place(&runner, LAYER).1[0] % GRID_WIDTH, 9 % GRID_WIDTH);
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
                Beat | Bar => played(&twin, cycle),
            };
            assert_eq!(played(&runner, cycle), expected, "{case}, picks {picks}");
            assert_eq!(runner.layer_is_in_time(LAYER) || picks, at != Step || picks);
            assert_eq!(
                runner.transport.layer_pulse_accumulators[LAYER],
                twin.transport.layer_pulse_accumulators[LAYER]
            );
        }
    });
}

/// A loop of 16 steps, its one press on the first: at 1/8 it takes two bars, and set to 1/16 in the
/// first it starts over on the next bar.
#[test]
fn a_loop_at_a_new_step_rate_starts_on_the_bar() {
    let mut runner = band();
    let mut steps = vec![json!([]); 16];
    steps[0] = json!([{ "tile": 3, "kind": "press" }]);
    steps[1] = json!([{ "tile": 3, "kind": "release" }]);
    let config = json!({ "mode": "play", "lengthSteps": 16 });
    let state = json!({ "mode": "play", "lengthSteps": 16, "steps": steps });
    runner
        .replace_layer_engine_with_config(LOOPER, NativeBehavior::Looper, config, Some(state))
        .unwrap();
    runner.transport.layer_algorithm_step_pulses[LOOPER] = 12;
    press_play(&mut runner);
    run_to(&mut runner, 40);
    runner.catch_up_menu();
    set_menu_enum(&mut runner, "layers.2.algorithmStep", "1/16");
    let mut strikes = Vec::new();
    while runner.transport.current_ppqn_pulse < 300 {
        let heard = internal_pulses(&mut runner, 1);
        if !notes_of(&heard, LOOPER).is_empty() {
            strikes.push(runner.transport.current_ppqn_pulse);
        }
    }
    assert_eq!(strikes, [96, 192, 288]);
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
            assert_eq!(runner.transport.layer_origins[LAYER], 192);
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
        ("pageX", 2),
    ];
    for (row, value) in edits {
        for scans in [false, true] {
            for still in [Pause, Freeze] {
                let mut runner = counting(("sequencer", "advanceSteps", 2), scans, Bar);
                let mut twin = counting(("sequencer", "advanceSteps", 2), scans, Bar);
                for runner in [&mut runner, &mut twin] {
                    set_menu_number(runner, "layers.4.build.sequencer.pagesX", 3);
                }
                let page = |runner: &NativeRunner| {
                    runner.layers[LAYER].engine.state().page_in_view().unwrap()
                };
                run_to(&mut runner, 20);
                stop_at_once(&mut runner, still, LAYER);
                run_to(&mut runner, 130);
                run_to(&mut twin, 130);
                assert_ne!(page(&runner), page(&twin));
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
