//! Two Sequencers side by side, and one layer at the default rates, on each clock: what the tests of
//! Link edits, page picks and the two clocks play.

use super::audio_restart_persistence::{enter_edit, press, turn};
use super::midi_note_in::press_play;
use super::*;

pub(super) const STEP: u32 = 12;
pub(super) const PASS: usize = GRID_WIDTH;

/// Two Sequencers scanning columns at 1/8, one pass a bar: L1 is the one the tests change.
pub(super) fn two_scans() -> NativeRunner {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    select_behavior(&mut runner, "sequencer");
    runner.select_layer_behavior(1, "sequencer").unwrap();
    for layer in 2..runner.layers.len() {
        runner.select_layer_behavior(layer, "none").unwrap();
    }
    for layer in 0..2 {
        runner.layers[layer].link.scan_unit = "1/8".into();
    }
    runner.rebuild_menu();
    runner
}

/// Turns the menu row `key` by `delta` and leaves it.
pub(super) fn turn_row(runner: &mut NativeRunner, key: &str, delta: i32) {
    runner.catch_up_menu();
    enter_edit(runner, key);
    turn(runner, delta);
    press(runner);
}

pub(super) fn set_direction(runner: &mut NativeRunner, to: ScanDirection) {
    let place = |direction| ScanDirection::ALL.iter().position(|one| *one == direction);
    let from = place(runner.layers[0].link.scan_direction).unwrap() as i32;
    let delta = place(to).unwrap() as i32 - from;
    if delta != 0 {
        turn_row(runner, "layers.0.link.scanDirection", delta);
    }
    assert_eq!(runner.layers[0].link.scan_direction, to);
}

pub(super) fn line(runner: &NativeRunner, layer: usize) -> Vec<usize> {
    runner.layers[layer].engine.shown_scan_line().collect()
}

/// The column `layer`'s line played last.
pub(super) fn column(runner: &NativeRunner, layer: usize) -> usize {
    line(runner, layer)[0] % GRID_WIDTH
}

/// The columns `layer`'s line plays over the next `steps` steps.
pub(super) fn columns(runner: &mut NativeRunner, layer: usize, steps: usize) -> Vec<usize> {
    (0..steps)
        .map(|_| {
            internal_pulses(runner, STEP);
            column(runner, layer)
        })
        .collect()
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Clock {
    Internal,
    Swung,
    External,
}

pub(super) const CLOCKS: [Clock; 3] = [Clock::Internal, Clock::Swung, Clock::External];

/// L1 playing `behavior` at 1/8 under a line at 1/16, or without one, before Play.
pub(super) fn one_layer(clock: Clock, behavior: &str, scan_mode: ScanMode) -> NativeRunner {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    for layer in 1..runner.layers.len() {
        runner.select_layer_behavior(layer, "none").unwrap();
    }
    runner.layers[0].link.scan_unit = "1/16".into();
    select_behavior(&mut runner, behavior);
    runner.rebuild_menu();
    set_scan_mode(&mut runner, scan_mode);
    assert_eq!(runner.layer_step_rate_pulses(0), 12);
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

pub(super) fn set_scan_mode(runner: &mut NativeRunner, to: ScanMode) {
    if runner.layers[0].link.scan_mode != to {
        let delta = if to == ScanMode::Scanning { 1 } else { -1 };
        turn_row(runner, "layers.0.link.scanMode", delta);
    }
    assert_eq!(runner.layers[0].link.scan_mode, to);
}

/// Play, up to clock pulse `pulse`; on an external clock `None` stops before its first clock.
pub(super) fn play_to(runner: &mut NativeRunner, clock: Clock, pulse: Option<u32>) {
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

pub(super) fn pulses(runner: &mut NativeRunner, clock: Clock, count: u32) -> Vec<RunnerMessage> {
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

/// What the binding picker binds an X slot to for `key`.
pub(super) fn x_binding(runner: &NativeRunner, key: &str) -> NativeParamBinding {
    let mut offered = Vec::new();
    offered_bindings(&runner.menu.browsable_root(), &mut offered);
    let spec = offered.into_iter().find(|binding| binding.key == key);
    crate::native_runner::binding_specs::native_binding_from_spec(spec.expect(key))
}
