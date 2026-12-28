//! Sync: a layer, its behavior or its scan goes where it would be had it always run as it does now.

use super::*;

/// Puts `id` with `config` on L2, a layer that does not scan.
fn on_world(runner: &mut NativeRunner, id: &str, config: Value) {
    runner.select_layer_behavior(WORLD, id).unwrap();
    let behavior = platform_core::get_native_behavior(id).unwrap();
    runner
        .replace_layer_engine_with_config(WORLD, behavior, config.clone(), None)
        .unwrap();
    runner.layers[WORLD].behavior_config = config;
    runner.refresh_all_layer_links();
    runner.rebuild_menu();
    press_play(runner);
}

/// A pattern's tiles change from one Cycle to the next, so whole bars off are still off.
#[test]
fn every_pattern_restarted_on_any_bar_syncs_back() {
    let patterns = platform_core::list_native_behavior_ids()
        .iter()
        .copied()
        .filter(|id| platform_core::get_native_behavior(id).unwrap().is_pattern())
        .collect::<Vec<_>>();
    assert!(patterns.len() > 10, "{patterns:?}");
    for id in patterns {
        for bar in 1..=4 {
            let [mut runner, mut twin] = [(); 2].map(|()| {
                let mut runner = band();
                runner.select_layer_behavior(PATTERN, id).unwrap();
                runner.layers[PATTERN].link.scan_mode = ScanMode::None;
                runner.refresh_all_layer_links();
                press_play(&mut runner);
                runner
            });
            run_to(&mut runner, bar * 96 - 1);
            tap(&mut runner, RestartLayer, PATTERN);
            run_to(&mut runner, bar * 96 + 30);
            assert!(!in_time(&runner, PATTERN), "{id}, bar {bar}");
            tap(&mut runner, SyncLayer, PATTERN);
            assert_eq!(toast(&runner), "L4 waits for bar");
            run_to(&mut runner, (bar + 1) * 96);
            assert!(in_time(&runner, PATTERN), "{id}, bar {bar}");
            run_to(&mut twin, (bar + 1) * 96);
            for pulse in 0..192 {
                assert_eq!(
                    place(&runner, PATTERN),
                    place(&twin, PATTERN),
                    "{id}, bar {bar}, {pulse}"
                );
                internal_pulses(&mut runner, 1);
                internal_pulses(&mut twin, 1);
            }
        }
    }
}

/// Raindrops and Life with one spawn every 7 steps and nothing that lives longer than the fall or a
/// step.
fn spawning_worlds() -> [(&'static str, Value); 2] {
    let drops = json!({ "autoDropInterval": 7, "splashRadius": 0 });
    let cells = json!({
        "cells": vec![false; 64],
        "randomCellsPerTick": 1,
        "randomTickInterval": 7,
        "gliderSpawnInterval": 0,
    });
    [("raindrops", drops), ("life", cells)]
}

/// The pulses up to `until` on which L2's world spawns.
fn spawns(runner: &mut NativeRunner, id: &str, until: u64) -> Vec<u64> {
    let fresh = |runner: &NativeRunner| {
        let tiles = place(runner, WORLD).0;
        let from = if id == "raindrops" { 56 } else { 0 };
        tiles[from..].iter().any(|lit| *lit)
    };
    let mut at = Vec::new();
    while runner.transport.current_ppqn_pulse < until {
        let before = fresh(runner);
        internal_pulses(runner, 1);
        if fresh(runner) && !before {
            at.push(runner.transport.current_ppqn_pulse);
        }
    }
    at
}

/// A step is 8 pulses, so a spawn comes every 56 in time, after 56 from a restart, and as much later
/// as a pause was long; a Sync brings it back.
#[test]
fn a_worlds_interval_starts_over_waits_and_comes_back_in_time() {
    for (id, config) in spawning_worlds() {
        for (action, back_on, late) in [
            (RestartLayer, None, vec![72, 128]),
            (PauseLayer, Some(PauseLayer), vec![136]),
            (PauseBehavior, Some(PauseBehavior), vec![136]),
        ] {
            let case = format!("{id}, {action:?}");
            let mut runner = band();
            on_world(&mut runner, id, config.clone());
            set_launch_at(&mut runner, Beat);
            run_to(&mut runner, 60);
            tap(&mut runner, action, WORLD);
            assert_eq!(spawns(&mut runner, id, 71), Vec::<u64>::new(), "{case}");
            if let Some(action) = back_on {
                run_to(&mut runner, 80);
                tap(&mut runner, action, WORLD);
            }
            assert_eq!(spawns(&mut runner, id, 150), late, "{case}");
            assert!(!in_time(&runner, WORLD), "{case}");
            tap(&mut runner, SyncLayer, WORLD);
            run_to(&mut runner, 168);
            assert!(in_time(&runner, WORLD), "{case}");
            assert_eq!(
                spawns(&mut runner, id, 450),
                [168 + 56, 280, 336, 392, 448],
                "{case}"
            );
        }
    }
}

/// Sync Layer brings each layer to where one that never left is.
#[test]
fn a_synced_layer_goes_on_like_one_that_never_left() {
    for layer in LAYERS.into_iter().filter(|layer| *layer != WORLD) {
        for at in LaunchAt::ALL {
            for pauses in [false, true] {
                let mut runner = playing();
                let mut twin = playing();
                run_to(&mut runner, 125);
                if pauses {
                    tap_and_land(&mut runner, PauseLayer, layer);
                } else {
                    put_off_time(&mut runner, layer);
                }
                set_launch_at(&mut runner, at);
                run_to(&mut runner, 140);
                tap(&mut runner, SyncLayer, layer);
                while waits(&runner, layer) {
                    internal_pulses(&mut runner, 1);
                }
                let now = runner.transport.current_ppqn_pulse;
                run_to(&mut twin, now);
                let case = format!("L{} at {at:?}, paused {pauses}", layer + 1);
                assert!(in_time(&runner, layer), "{case}");
                if layer == LOOPER {
                    // A press the loop was put past comes with its next pass.
                    run_to(&mut runner, now + 30);
                    run_to(&mut twin, now + 30);
                }
                assert_same_from_here(&mut runner, &mut twin, layer, &case);
            }
        }
    }
}

/// Each part comes back in time by itself.
#[test]
fn a_sync_of_one_part_leaves_the_other_where_it_is() {
    for (sync, restart, other) in [
        (SyncBehavior, RestartBehavior, RestartScan),
        (SyncScan, RestartScan, RestartBehavior),
    ] {
        let mut runner = playing();
        set_launch_at(&mut runner, Beat);
        run_to(&mut runner, 30);
        tap_and_land(&mut runner, RestartLayer, SCAN);
        set_menu_number(&mut runner, "layers.0.build.sequencer.pagesX", 2);
        runner.catch_up_menu();
        set_menu_number(&mut runner, "layers.0.build.sequencer.advanceSteps", 8);
        internal_pulses(&mut runner, 5);
        assert!(runner.launch_is_out_of_time(restart, SCAN), "{sync:?}");
        assert!(runner.launch_is_out_of_time(other, SCAN), "{sync:?}");
        tap_and_land(&mut runner, sync, SCAN);
        assert!(!runner.launch_is_out_of_time(restart, SCAN), "{sync:?}");
        assert!(runner.launch_is_out_of_time(other, SCAN), "{sync:?}");
        assert!(runner.launch_is_out_of_time(RestartLayer, SCAN));
    }
}

/// A layer that started over in the middle of a bar keeps its own start through a new Scan Unit, until a
/// Sync.
#[test]
fn a_start_of_its_own_stays_through_an_edit_until_a_sync() {
    let mut runner = playing();
    let mut twin = playing();
    set_launch_at(&mut runner, Beat);
    run_to(&mut runner, 20);
    tap(&mut runner, RestartLayer, SCAN);
    run_to(&mut runner, 24 + 50);
    run_to(&mut twin, 50);
    for one in [&mut runner, &mut twin] {
        one.catch_up_menu();
        set_menu_enum(one, "layers.0.link.scanUnit", "1/16");
    }
    assert!(!in_time(&runner, SCAN));
    assert_same_from_here(&mut runner, &mut twin, SCAN, "24 pulses later");

    tap_and_land(&mut runner, SyncLayer, SCAN);
    let now = runner.transport.current_ppqn_pulse;
    run_to(&mut twin, now);
    assert!(in_time(&runner, SCAN));
    assert_same_from_here(&mut runner, &mut twin, SCAN, "synced");
}
