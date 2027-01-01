//! Every step is the world's move and then what it plays, the first one on the downbeat: at Play,
//! at an external Start's first clock and on the bar of a Launch, whatever the behavior.

use super::midi_note_in::press_play;
use super::*;
use crate::native_runner::launch::LaunchAction;

const STEP: u32 = 12;

fn life(cells: &[usize], scan_mode: ScanMode) -> NativeRunner {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    for layer in 1..runner.layers.len() {
        runner.select_layer_behavior(layer, "none").unwrap();
    }
    let lit = (0..GRID_WIDTH * GRID_HEIGHT)
        .map(|tile| cells.contains(&tile))
        .collect::<Vec<_>>();
    runner
        .replace_layer_engine_with_config(
            0,
            NativeBehavior::Life,
            json!({ "cells": lit, "randomCellsPerTick": 0 }),
            None,
        )
        .unwrap();
    let link = &mut runner.layers[0].link;
    link.scan_mode = scan_mode;
    link.scan_unit = "1/8".into();
    scan_every_lit_step(link);
    runner.refresh_all_layer_links();
    runner
}

fn cells(runner: &NativeRunner) -> Vec<usize> {
    let tiles = runner.layers[0].engine.model().tiles;
    (0..tiles.len()).filter(|tile| tiles[*tile]).collect()
}

fn external(runner: &mut NativeRunner) {
    runner.transport.sync_source = SyncSource::External;
    runner.midi.respond_to_start_stop = true;
    runner.test_set_midi_enabled(true);
}

pub(super) fn clocks(runner: &mut NativeRunner, pulses: u32) -> Vec<RunnerMessage> {
    runner
        .send(HostMessage::MidiRealtimeClock {
            pulses,
            arrival: None,
        })
        .unwrap()
}

/// A blinker down column 2, which plays three notes, and its next generation along one grid row,
/// which plays one and reaches column 1.
const BLINKER: [usize; 3] = [17, 25, 33];
const TURNED: [usize; 3] = [24, 25, 26];

fn first_step(clocked: bool, scan_mode: ScanMode) -> (NativeRunner, Vec<RunnerMessage>) {
    let mut runner = life(&BLINKER, scan_mode);
    let messages = if clocked {
        external(&mut runner);
        let start = runner.send(HostMessage::MidiRealtimeStart).unwrap();
        assert!(musical_note_ons(&start).is_empty(), "waits for the clock");
        assert_eq!(cells(&runner), BLINKER);
        clocks(&mut runner, 1)
    } else {
        press_play_key(&mut runner)
    };
    (runner, messages)
}

fn press_play_key(runner: &mut NativeRunner) -> Vec<RunnerMessage> {
    device_input(runner, json!({ "type": "button_s", "pressed": true }))
}

#[test]
fn a_world_moves_and_plays_what_came_of_it_on_the_downbeat() {
    for clocked in [false, true] {
        for scan_mode in [ScanMode::Scanning, ScanMode::None] {
            let (mut runner, messages) = first_step(clocked, scan_mode);
            let case = format!("{scan_mode:?}, external clock {clocked}");
            assert_eq!(cells(&runner), TURNED, "{case}");
            assert_eq!(musical_note_ons(&messages).len(), 1, "{case}");
            let pulses = if clocked { clocks } else { internal_pulses };
            assert!(musical_note_ons(&pulses(&mut runner, STEP - 1)).is_empty());
            assert_eq!(cells(&runner), TURNED, "{case}");
            let next = musical_note_ons(&pulses(&mut runner, 1));
            assert_eq!(cells(&runner), BLINKER, "{case}");
            assert_eq!(next.len(), 3, "{case}");
        }
    }
}

/// Pause and Resume add no step: the layer goes on to the step it was in.
#[test]
fn resume_plays_no_step_of_its_own() {
    let (mut runner, _) = first_step(false, ScanMode::None);
    internal_pulses(&mut runner, 5);
    press_play_key(&mut runner);
    assert_eq!(runner.transport.transport, RuntimeTransportState::Paused);
    assert!(musical_note_ons(&press_play_key(&mut runner)).is_empty());
    assert_eq!(cells(&runner), TURNED);
    internal_pulses(&mut runner, STEP - 5);
    assert_eq!(cells(&runner), BLINKER);
    assert_eq!(runner.transport.layer_clocks[0].behavior.ticks, 2);
}

/// Tiles pressed while stopped sound at the press and not once more at Play, whether they stay lit
/// as a Life block does or are held as a key; a tile the first move leaves dark gets its Off.
#[test]
fn a_tile_pressed_while_stopped_is_heard_once() {
    for (behavior, presses) in [("life", vec![27, 28, 35, 36]), ("keys", vec![27])] {
        let mut runner = life(&[], ScanMode::None);
        runner.select_layer_behavior(0, behavior).unwrap();
        runner.layers[0].link.stable.action = TriggerAction::None;
        runner.refresh_all_layer_links();
        runner.instruments[0].note_behavior = NoteBehavior::Hold;
        let mut heard = 0;
        for tile in &presses {
            let (x, y) = (tile % GRID_WIDTH, tile / GRID_WIDTH);
            let press = json!({ "type": "grid_press", "x": x, "y": y });
            heard += musical_note_ons(&device_input(&mut runner, press)).len();
        }
        assert_eq!(heard, presses.len(), "{behavior}");
        let play = press_play_key(&mut runner);
        assert!(musical_note_ons(&play).is_empty(), "{behavior}");
        assert!(musical_note_ons(&internal_pulses(&mut runner, 3 * STEP)).is_empty());
    }
}

/// Every behavior, scanning or not, has played n + 1 steps n step lengths after Play and after
/// the bar of a restart from the Launch page, a scanning one on its first column there.
#[test]
fn every_behavior_steps_first_on_the_downbeat_and_on_a_restarts_bar() {
    for behavior in NativeBehavior::ALL {
        for scan_mode in [ScanMode::None, ScanMode::Scanning] {
            let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
            runner.select_layer_behavior(0, behavior.id()).unwrap();
            runner.layers[0].link.scan_mode = scan_mode;
            runner.layers[0].link.scan_unit = "1/8".into();
            runner.refresh_all_layer_links();
            let steps = |runner: &NativeRunner| match scan_mode {
                ScanMode::Scanning => runner.layers[0].engine.interpretation_tick() as u64,
                ScanMode::None => runner.transport.layer_clocks[0].behavior.ticks,
            };
            let case = format!("{}, {scan_mode:?}", behavior.id());
            press_play(&mut runner);
            assert_eq!(steps(&runner), 1, "{case}");
            internal_pulses(&mut runner, 7 * STEP);
            assert_eq!(steps(&runner), 8, "{case}");
            runner
                .press_launch(LaunchAction::RestartLayer, 0, false)
                .unwrap();
            internal_pulses(&mut runner, STEP);
            if behavior == NativeBehavior::None {
                assert_eq!(
                    steps(&runner),
                    9,
                    "a layer without a world starts nothing over"
                );
                continue;
            }
            assert_eq!(steps(&runner), 1, "{case}");
            let line = runner.layers[0].engine.shown_scan_line().next();
            let first = (scan_mode == ScanMode::Scanning).then_some(0);
            assert_eq!(line.map(|tile| tile % GRID_WIDTH), first, "{case}");
        }
    }
}

/// Layers on every Step Rate start together, and again after Stop: each steps on the downbeat and
/// then every step length, all of them on the bar where their rates meet.
#[test]
fn layers_on_different_step_rates_start_together_at_every_play() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    let rates = [3, 4, 6, 8, 12, 16, 24, 48];
    for (layer, rate) in rates.into_iter().enumerate() {
        let behavior = if layer % 2 == 0 { "life" } else { "sequencer" };
        runner.select_layer_behavior(layer, behavior).unwrap();
        runner.set_layer_step_rate_pulses(layer, rate);
        runner.layers[layer].link.scan_mode = ScanMode::None;
    }
    runner.refresh_all_layer_links();
    let steps = |runner: &NativeRunner| {
        std::array::from_fn::<_, 8, _>(|layer| runner.transport.layer_clocks[layer].behavior.ticks)
    };
    for _ in 0..2 {
        press_play(&mut runner);
        assert_eq!(steps(&runner), [1; 8]);
        internal_pulses(&mut runner, 95);
        assert_eq!(steps(&runner), rates.map(|rate| 96 / u64::from(rate)));
        internal_pulses(&mut runner, 1);
        assert_eq!(steps(&runner), rates.map(|rate| 96 / u64::from(rate) + 1));
        runner.send(HostMessage::TransportStop).unwrap();
        assert_eq!(steps(&runner), [0; 8]);
    }
}
