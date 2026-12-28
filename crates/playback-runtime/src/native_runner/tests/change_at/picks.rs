//! A behavior picked while playing changes the layer's step length: with the default rates a step
//! is 1/8 before the layer scans and 1/16 after, so its steps since Play are counted anew.

use super::super::bound_behavior_actions::select_layer;
use super::*;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(in crate::native_runner::tests) enum Clock {
    Internal,
    Swung,
    External,
}

pub(in crate::native_runner::tests) const CLOCKS: [Clock; 3] =
    [Clock::Internal, Clock::Swung, Clock::External];

/// L1 playing `behavior` at the default rates, scanning or not, before Play.
pub(in crate::native_runner::tests) fn default_rates(
    clock: Clock,
    behavior: &str,
    scan_mode: ScanMode,
) -> NativeRunner {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    for layer in 1..runner.layers.len() {
        runner.select_layer_behavior(layer, "none").unwrap();
    }
    select_behavior(&mut runner, behavior);
    runner.rebuild_menu();
    set_scan_mode(&mut runner, scan_mode);
    assert_eq!(runner.layer_step_rate_pulses(0), 12);
    assert_eq!(runner.layers[0].link.scan_unit, "1/16");
    match clock {
        Clock::Internal => {}
        Clock::Swung => (runner.transport.swing_a, runner.transport.swing_b) = (7, 1),
        Clock::External => {
            runner.transport.sync_source = SyncSource::External;
            runner.midi.respond_to_start_stop = true;
            runner.test_set_midi_enabled(true);
        }
    }
    runner
}

pub(in crate::native_runner::tests) fn set_scan_mode(runner: &mut NativeRunner, to: ScanMode) {
    if runner.layers[0].link_as_set().scan_mode != to {
        let delta = if to == ScanMode::Scanning { 1 } else { -1 };
        turn_row(runner, "layers.0.link.scanMode", delta);
    }
    assert_eq!(runner.layers[0].link_as_set().scan_mode, to);
}

/// Play, up to clock pulse `pulse`; on an external clock `None` stops before its first clock.
pub(in crate::native_runner::tests) fn play_to(
    runner: &mut NativeRunner,
    clock: Clock,
    pulse: Option<u32>,
) {
    if matches!(clock, Clock::External) {
        runner.send(HostMessage::MidiRealtimeStart).unwrap();
        if pulse.is_some() {
            pulses(runner, clock, 1);
        }
    } else {
        press_play(runner);
    }
    pulses(runner, clock, pulse.unwrap_or(0));
}

pub(in crate::native_runner::tests) fn pulses(
    runner: &mut NativeRunner,
    clock: Clock,
    count: u32,
) -> Vec<RunnerMessage> {
    (0..count)
        .flat_map(|_| {
            if matches!(clock, Clock::External) {
                let clock = HostMessage::MidiRealtimeClock {
                    pulses: 1,
                    arrival: None,
                };
                runner.send(clock).unwrap()
            } else {
                internal_pulses(runner, 1)
            }
        })
        .collect()
}

fn page_count(runner: &NativeRunner) -> Value {
    runner.serialized_state_for_layer(0).unwrap()["tickCounter"].clone()
}

/// L1's line and page count run pulse by pulse as in `since_play`, for two bars.
fn assert_in_time(
    runner: &mut NativeRunner,
    since_play: &mut NativeRunner,
    clock: Clock,
    case: &str,
) {
    for pulse in 0..192 {
        assert_eq!(
            line(runner, 0),
            line(since_play, 0),
            "{case}, pulse {pulse}"
        );
        assert_eq!(
            page_count(runner),
            page_count(since_play),
            "{case}, pulse {pulse}"
        );
        pulses(runner, clock, 1);
        pulses(since_play, clock, 1);
    }
}

fn assert_stays_in_time(
    runner: &mut NativeRunner,
    since_play: &mut NativeRunner,
    clock: Clock,
    case: &str,
) {
    assert_in_time(runner, since_play, clock, case);
    shift_back(runner);
    assert_in_time(runner, since_play, clock, &format!("{case}, restarted"));
    if runner.layers[0].link.scan_mode == ScanMode::Scanning {
        pulses(runner, clock, 25);
        pulses(since_play, clock, 25);
        set_change_at(runner, Step);
        shift_back(runner);
        pulses(runner, clock, 31);
        pulses(since_play, clock, 31);
        assert_ne!(line(runner, 0), line(since_play, 0), "{case}, shifted");
    }
}

/// A Sequencer picked over Life or None on the third beat stands where one scanning since Play
/// does.
#[test]
fn a_sequencer_picked_on_the_third_beat_stands_on_the_first_column() {
    for from in ["life", "none"] {
        let mut runner = default_rates(Clock::Internal, from, ScanMode::None);
        play_to(&mut runner, Clock::Internal, Some(48));
        select_behavior(&mut runner, "sequencer");
        assert_eq!(column(&runner, 0), 0, "the ninth 1/16 step, over {from}");
        assert_eq!(runner.transport.layer_clocks[0].line.ticks, 9);
    }
}

#[test]
fn a_behavior_picked_mid_bar_runs_as_one_scanning_since_play() {
    for clock in CLOCKS {
        for from in ["life", "none"] {
            for to in ["sequencer", "euclid"] {
                for at in [None, Some(0), Some(3), Some(48), Some(53), Some(103)] {
                    let mut since_play = default_rates(clock, to, ScanMode::Scanning);
                    let mut runner = default_rates(clock, from, ScanMode::None);
                    play_to(&mut since_play, clock, at);
                    play_to(&mut runner, clock, at);
                    select_behavior(&mut runner, to);
                    set_scan_mode(&mut runner, ScanMode::Scanning);
                    let case = format!("{clock:?}, {to} over {from} at {at:?}");
                    assert_stays_in_time(&mut runner, &mut since_play, clock, &case);
                }
            }
        }
    }
}

/// After Launch Layer the layer's steps count from the bar it started over on.
#[test]
fn a_pick_after_a_launch_counts_from_the_launch() {
    let clock = Clock::Internal;
    let mut since_play = default_rates(clock, "sequencer", ScanMode::Scanning);
    let mut runner = default_rates(clock, "life", ScanMode::None);
    for runner in [&mut since_play, &mut runner] {
        play_to(runner, clock, Some(50));
        runner.play_live.launch[0].waiting.launch = true;
        pulses(runner, clock, 87);
    }
    assert_eq!(runner.transport.layer_origins[0], 96);
    select_behavior(&mut runner, "sequencer");
    assert_stays_in_time(&mut runner, &mut since_play, clock, "launched");
}

/// L2's X turns L1's Scan Mode on inside a step, which swing can place between two clock pulses:
/// at `step` L1 at once steps where one scanning since Play does, and plays no step twice.
#[test]
fn a_scan_mode_turned_on_by_another_layers_step_steps_in_time() {
    for swing in [4, 5, 7, 1] {
        for unit in ["1/8", "1/16", "1/16T", "1/32"] {
            for lit in [4, 5, 7] {
                let started = |scan_mode| {
                    let mut runner = default_rates(Clock::Internal, "sequencer", scan_mode);
                    (runner.transport.swing_a, runner.transport.swing_b) = (swing, swing);
                    runner.layers[0].link.change_at = Step;
                    runner.select_layer_behavior(1, "sequencer").unwrap();
                    runner.layers[1].link.scan_unit = unit.into();
                    runner
                };
                let mut since_play = started(ScanMode::Scanning);
                let mut runner = started(ScanMode::None);
                let binding = x_binding(&runner, "layers.0.link.scanMode");
                select_layer(&mut runner, 1);
                grid_tap(&mut runner, lit, 2);
                select_layer(&mut runner, 0);
                runner.layers[1].param_mods.x[0] = Some(binding);
                for runner in [&mut runner, &mut since_play] {
                    play_to(runner, Clock::Internal, Some(1));
                }
                assert_eq!(runner.layers[0].link.scan_mode, ScanMode::None);
                let mut waited = 1;
                while runner.layers[0].link.scan_mode == ScanMode::None {
                    assert!(waited < 96, "L2 never turned it on");
                    for runner in [&mut runner, &mut since_play] {
                        pulses(runner, Clock::Internal, 1);
                    }
                    waited += 1;
                }
                let steps = |runner: &NativeRunner| runner.layers[0].engine.interpretation_tick();
                let ahead = steps(&since_play) - steps(&runner);
                for pulse in 0..192 {
                    assert_eq!(
                        steps(&since_play) - steps(&runner),
                        ahead,
                        "swing {swing}, {unit}, column {lit}, pulse {pulse}"
                    );
                    pulses(&mut runner, Clock::Internal, 1);
                    pulses(&mut since_play, Clock::Internal, 1);
                }
            }
        }
    }
}

/// What the binding picker binds an X slot to for `key`.
pub(super) fn x_binding(runner: &NativeRunner, key: &str) -> NativeParamBinding {
    let mut offered = Vec::new();
    offered_bindings(&runner.menu.browsable_root(), &mut offered);
    let spec = offered.into_iter().find(|binding| binding.key == key);
    crate::native_runner::binding_specs::native_binding_from_spec(spec.expect(key))
}
