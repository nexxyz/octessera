//! With Seeded on, what a restart starts over repeats: a behavior's world, and Link's dice.

use super::midi_note_in::press_play;
use super::restart_layer::restart_row;
use super::*;
use crate::native_runner::launch::LaunchAction;
use crate::native_runner::{TileProbability, TriggerProbabilityMode};

/// With Link's Seeded on, its dice start over with Restart Layer and with the part that plays the
/// notes, so the phrase repeats; with it off every start rolls its own.
#[test]
fn a_seeded_layer_repeats_its_phrase_at_each_restart_and_launch() {
    let phrase = |runner: &mut NativeRunner| {
        (0..32)
            .map(|_| {
                let mut heard = musical_note_ons(&internal_pulses(runner, 12));
                heard.retain(|(channel, _)| *channel == 0);
                heard
            })
            .collect::<Vec<_>>()
    };
    for seeded in [true, false] {
        for (launch, scan_mode, repeats) in [
            (None, ScanMode::Scanning, true),
            (Some(LaunchAction::RestartLayer), ScanMode::Scanning, true),
            (Some(LaunchAction::RestartScan), ScanMode::Scanning, true),
            (
                Some(LaunchAction::RestartBehavior),
                ScanMode::Scanning,
                false,
            ),
            (Some(LaunchAction::RestartBehavior), ScanMode::None, true),
        ] {
            let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
            let scans = scan_mode == ScanMode::Scanning;
            select_behavior(&mut runner, if scans { "sequencer" } else { "euclid" });
            for x in (0..GRID_WIDTH).step_by(2).filter(|_| scans) {
                grid_tap(&mut runner, x, 2);
                grid_tap(&mut runner, x, 5);
            }
            let layer = &mut runner.layers[0];
            layer.link.scan_mode = scan_mode;
            layer.link.scan_unit = "1/8".into();
            layer.link.seeded = seeded;
            layer.link.trigger_probability_mode = TriggerProbabilityMode::Custom;
            layer.link.trigger_probability_low_pct = 50;
            layer.trigger_probability_map = [TileProbability::Low; 64];
            runner.refresh_all_layer_links();
            press_play(&mut runner);
            let [first, again] = [(); 2].map(|()| {
                if let Some(action) = launch {
                    runner.press_launch(action, 0, false).unwrap();
                    while runner.change_is_queued() {
                        internal_pulses(&mut runner, 1);
                    }
                } else {
                    restart_row(&mut runner);
                }
                phrase(&mut runner)
            });
            assert!(first.iter().any(|notes| !notes.is_empty()));
            assert_eq!(first == again, seeded && repeats, "{launch:?} {scans}");
        }
    }
}

/// A Seeded world repeats at each Restart Layer, though its Interval stays in time.
#[test]
fn a_seeded_world_repeats_at_each_restart() {
    for behavior in ["crystal_growth", "bounce", "raindrops"] {
        let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
        select_behavior(&mut runner, behavior);
        runner.layers[0].seeded = true;
        press_play(&mut runner);
        let mut world = || {
            let step = runner.step_pulses_for_layer(0);
            internal_pulses(&mut runner, step * 240);
            restart_row(&mut runner);
            (0..48)
                .map(|_| {
                    internal_pulses(&mut runner, step);
                    runner.layers[0].engine.model().unwrap().tiles
                })
                .collect::<Vec<_>>()
        };
        let first = world();
        assert!(first == world(), "{behavior}");
    }
}
