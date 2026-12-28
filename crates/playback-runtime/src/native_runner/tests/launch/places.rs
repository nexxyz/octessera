//! Where a layer is: every pattern and every world that spawns by an Interval comes back to where one
//! that never left is, and a layer whose place matches gets the song's bars back.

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
fn every_pattern_launched_on_any_bar_syncs_back() {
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
            tap(&mut runner, Launch, PATTERN);
            run_to(&mut runner, bar * 96 + 30);
            assert!(!runner.layer_is_in_time(PATTERN), "{id}, bar {bar}");
            tap(&mut runner, Sync, PATTERN);
            assert_eq!(toast(&runner), "L4 waits for bar");
            run_to(&mut runner, (bar + 1) * 96);
            assert!(runner.layer_is_in_time(PATTERN), "{id}, bar {bar}");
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

/// A step is 8 pulses, so a spawn comes every 56.
#[test]
fn a_world_with_an_interval_spawns_where_it_would_after_a_sync_a_pause_and_a_freeze() {
    for (id, config) in spawning_worlds() {
        for action in [Launch, Pause, Freeze] {
            let case = format!("{id}, {action:?}");
            let mut runner = band();
            on_world(&mut runner, id, config.clone());
            set_launch_at(&mut runner, Beat);
            run_to(&mut runner, 60);
            tap(&mut runner, action, WORLD);
            assert_eq!(spawns(&mut runner, id, 71), Vec::<u64>::new(), "{case}");
            let back = if action == Launch { Sync } else { action };
            let heard = spawns(&mut runner, id, 150);
            if action == Launch {
                assert_eq!(heard, [72, 128], "{case}");
                assert!(!runner.layer_is_in_time(WORLD), "{case}");
            } else {
                assert!(runner.layer_is_in_time(WORLD), "{case}");
            }
            tap(&mut runner, back, WORLD);
            run_to(&mut runner, 168);
            assert!(runner.layer_is_in_time(WORLD), "{case}");
            assert_eq!(
                spawns(&mut runner, id, 450),
                [224, 280, 336, 392, 448],
                "{case}"
            );
        }
    }
}

/// A scan at 1/16 passes the grid in 48 pulses, so one launched on beat 3 is in time by its place,
/// yet its bars start there. Sync Layer and the Rate page's lit tile put them back on the song at
/// once, so the next Link change comes on the song's bar.
#[test]
fn a_sync_of_a_layer_in_place_puts_its_bars_back_on_the_song() {
    let sync: fn(&mut NativeRunner) = |runner| tap(runner, Sync, SCAN);
    let every: fn(&mut NativeRunner) = |runner| shift_tap(runner, Sync, SCAN);
    let rate: fn(&mut NativeRunner) = |runner| {
        runner.active_play_mode = ActivePlayMode::Page(PlayMode::Rate);
        held(runner, "button_shift", |runner| grid_tap(runner, 2, SCAN));
        runner.active_play_mode = ActivePlayMode::None;
    };
    let presses = [
        (sync, "L1 in time"),
        (every, "All in time"),
        (rate, "L1 in time"),
    ];
    for (press, says) in presses {
        let mut runner = band();
        let mut twin = band();
        for one in [&mut runner, &mut twin] {
            one.layers[SCAN].link.scan_unit = "1/16".into();
            one.refresh_all_layer_links();
            press_play(one);
        }
        set_launch_at(&mut runner, Beat);
        run_to(&mut runner, 40);
        tap(&mut runner, Launch, SCAN);
        run_to(&mut runner, 100);
        assert_eq!(runner.transport.layer_origins[SCAN], 48);
        assert!(runner.layer_is_in_time(SCAN));
        press(&mut runner);
        assert_eq!(toast(&runner), says);
        assert_eq!(runner.play_live.launch[SCAN].waiting, Default::default());
        assert_eq!(runner.transport.layer_origins, [0; GRID_HEIGHT]);
        run_to(&mut twin, 100);
        for one in [&mut runner, &mut twin] {
            set_menu_enum(one, "layers.0.link.scanDirection", "reverse");
        }
        assert_same_from_here(&mut runner, &mut twin, SCAN, says);
        assert_eq!(runner.transport.layer_origins, [0; GRID_HEIGHT]);
        assert_eq!(runner.transport.layer_clocks, twin.transport.layer_clocks);
    }
}
