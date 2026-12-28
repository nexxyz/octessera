//! Link changes that land while a layer is paused or frozen: what it counts comes back where one
//! that never stood still and got the same changes has it.

use super::*;

/// L5 with four pages, each with its own grid row lit, turning every `advance` steps.
fn turn_pages(runner: &mut NativeRunner, advance: usize) {
    let page = |row: usize| (0..64).map(|tile| tile / 8 == row).collect::<Vec<_>>();
    let stored = (0..4).map(|row| json!({ "x": row + 1, "y": 1, "tiles": page(row) }));
    let state = json!({
        "width": 8, "height": 8, "tiles": page(0), "pages": stored.collect::<Vec<_>>(),
    });
    let config = json!({ "pagesX": 4, "advanceSteps": advance });
    let behavior = platform_core::get_native_behavior("sequencer").unwrap();
    runner
        .replace_layer_engine_with_config(PAGES, behavior, config.clone(), Some(state))
        .unwrap();
    runner.layers[PAGES].behavior_config = config;
}

/// Runs `make`'s layer with `changes` landing on its bars, once let alone and once standing still by
/// `still` from `from` to past the last of them.
fn assert_changes_land_alike(
    make: &dyn Fn() -> NativeRunner,
    layer: usize,
    still: &[LaunchAction],
    from: u64,
    changes: &[(&str, &str)],
    case: &str,
) {
    let [mut runner, mut twin] = [make(), make()];
    run_to(&mut runner, from);
    for action in still {
        stop_at_once(&mut runner, *action, layer);
    }
    let shown = place(&runner, layer).0;
    for (at, (key, value)) in changes.iter().enumerate() {
        let at = from + 40 + 110 * at as u64;
        for one in [&mut runner, &mut twin] {
            run_to(one, at);
            one.catch_up_menu();
            set_menu_enum(one, &format!("layers.{layer}.{key}"), value);
        }
    }
    let landed = from + 40 + 110 * changes.len() as u64;
    run_to(&mut runner, landed);
    assert_eq!(place(&runner, layer).0, shown, "{case}: stands still");
    for action in still {
        stop_at_once(&mut runner, *action, layer);
    }
    // The tiles stand until the world's next step, which a scan line may read more than once.
    let world_step = u64::from(runner.step_pulses(layer, LayerClock::Behavior));
    let now = runner.transport.current_ppqn_pulse + world_step;
    run_to(&mut runner, now);
    run_to(&mut twin, now);
    let left = &twin.layers[layer];
    assert!(
        left.waiting_scan.is_none() && left.waiting_step_rate.is_none(),
        "{case}: they landed"
    );
    assert_eq!(runner.transport.layer_origins, twin.transport.layer_origins);
    assert_eq!(runner.transport.layer_clocks, twin.transport.layer_clocks);
    if layer == WORLD {
        // Its tiles stood still, so only its Interval and its line are where the twin's are.
        let next = |one: &NativeRunner| {
            (0..7 * GRID_WIDTH).find(|step| one.layers[WORLD].engine.stands_at(*step, *step))
        };
        assert!(next(&runner).is_some(), "{case}");
        assert_eq!(next(&runner), next(&twin), "{case}");
    } else {
        // A held note that ended with the pause strikes again with the next turn of the page, and a
        // press the loop was put past comes with its next pass.
        for pulse in 0..160 {
            if layer != LOOPER {
                assert_eq!(
                    place(&runner, layer),
                    place(&twin, layer),
                    "{case}, {pulse}"
                );
            }
            internal_pulses(&mut runner, 1);
            internal_pulses(&mut twin, 1);
        }
        assert_same_from_here(&mut runner, &mut twin, layer, case);
    }
}

fn assert_every_still_layer_comes_back(make: &dyn Fn() -> NativeRunner, layer: usize, case: &str) {
    let scans = make().layer_is_scanning(layer);
    let changes: [&[(&str, &str)]; 2] = if scans {
        [
            &[("link.scanUnit", "1/16")],
            &[("link.scanUnit", "1/16"), ("link.scanDirection", "reverse")],
        ]
    } else {
        [
            &[("algorithmStep", "1/4T")],
            &[("algorithmStep", "1/4T"), ("algorithmStep", "1/8T")],
        ]
    };
    let stills: [&[LaunchAction]; 3] = [&[Pause], &[Freeze], &[Pause, Freeze]];
    for changes in changes {
        for still in stills {
            for from in [13, 40, 85] {
                let case = format!("{case}, {still:?} from {from}, {} changes", changes.len());
                assert_changes_land_alike(make, layer, still, from, changes, &case);
            }
        }
    }
}

#[test]
fn page_turns_survive_link_changes_on_a_still_sequencer() {
    for scans in [false, true] {
        for advance in 1..=8 {
            let make = || {
                let mut runner = band();
                turn_pages(&mut runner, advance);
                if scans {
                    runner.layers[PAGES].link.scan_mode = ScanMode::Scanning;
                }
                runner.refresh_all_layer_links();
                runner.rebuild_menu();
                press_play(&mut runner);
                runner
            };
            let case = format!("Advance {advance}, scans {scans}");
            assert_every_still_layer_comes_back(&make, PAGES, &case);
        }
    }
}

#[test]
fn loops_patterns_and_intervals_survive_link_changes_on_a_still_layer() {
    for layer in [LOOPER, PATTERN, WORLD] {
        for scans in [false, true] {
            let make = || {
                let mut runner = band();
                if layer == WORLD {
                    runner.select_layer_behavior(WORLD, "raindrops").unwrap();
                    let config = json!({ "autoDropInterval": 7 });
                    let behavior = platform_core::get_native_behavior("raindrops").unwrap();
                    runner
                        .replace_layer_engine_with_config(WORLD, behavior, config, None)
                        .unwrap();
                }
                if scans {
                    runner.layers[layer].link.scan_mode = ScanMode::Scanning;
                }
                runner.refresh_all_layer_links();
                runner.rebuild_menu();
                press_play(&mut runner);
                runner
            };
            let case = format!("L{}, scans {scans}", layer + 1);
            assert_every_still_layer_comes_back(&make, layer, &case);
        }
    }
}

/// At Change At `step` a paused scan line goes on where it stopped, while the pages, which only Step
/// Rate counts, turn where they would have.
#[test]
fn a_paused_line_at_step_stops_and_the_page_count_runs_on() {
    let [mut runner, mut twin] = [(); 2].map(|_| {
        let mut runner = band();
        turn_pages(&mut runner, 8);
        let link = &mut runner.layers[PAGES].link;
        link.scan_mode = ScanMode::Scanning;
        link.change_at = Step;
        press_play(&mut runner);
        run_to(&mut runner, 40);
        runner
    });
    stop_at_once(&mut runner, Pause, PAGES);
    run_to(&mut runner, 130);
    tap(&mut runner, Pause, PAGES);
    run_to(&mut runner, 192);
    run_to(&mut twin, 192);
    let [ours, theirs] = [&runner, &twin].map(|runner| {
        let engine = &runner.layers[PAGES].engine;
        let state = engine.serialized_state().unwrap();
        (engine.interpretation_tick(), state["tickCounter"].clone())
    });
    assert_eq!(ours.1, theirs.1, "the count");
    assert!(ours.0 < theirs.0, "the line");
}
