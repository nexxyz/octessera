//! The Launch page: its five actions from the page, an Aux click and a Faders tile, on layers of
//! every kind, and what waits for Launch At.

use super::audio_restart_persistence::back;
use super::in_place_menu_actions::press_key;
use super::midi_note_in::press_play;
use super::step_landing::pulse_by_pulse;
use super::tempo_modulation::{map_cc, send_cc, set_menu_enum, set_menu_number};
use super::*;
use crate::native_runner::launch::{LaunchAction, LayerLaunch, WaitingLaunch};
use ChangeAt::{Bar, Beat, Step};
use LaunchAction::{Freeze, Launch, Pause, RestartScan, Sync};

mod counts;
mod held_notes;
mod held_through_restart;
mod landing;
mod link_changes;
mod loop_jumps;
mod loop_recording;
mod page;
mod places;
mod queued;
mod settings;
mod shared_notes;
mod still;
mod together;

const SCAN: usize = 0;
const WORLD: usize = 1;
const LOOPER: usize = 2;
const PATTERN: usize = 3;
const PAGES: usize = 4;
const EMPTY: usize = 5;
const LAYERS: [usize; 5] = [SCAN, WORLD, LOOPER, PATTERN, PAGES];
const STEPS: [u32; 5] = [12, 8, 6, 12, 12];
const NOTHING: [LayerLaunch; GRID_HEIGHT] = {
    let layer = LayerLaunch {
        paused: false,
        frozen: false,
        waiting: WaitingLaunch {
            pause: None,
            freeze: None,
            launch: false,
            restart_scan: false,
            sync: false,
            rate_sync: false,
        },
    };
    [layer; GRID_HEIGHT]
};

/// L1 a scanning Sequencer, L2 a glider, L3 a Looper with a loop of 5 steps, L4 a Euclid, L5 a
/// Sequencer that turns its two pages every 4 steps, each on its own Step Rate, the rest empty.
fn band() -> NativeRunner {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    let page = |lit: &[usize]| (0..64).map(|tile| lit.contains(&tile)).collect::<Vec<_>>();
    let sequencer = |lit: &[usize]| json!({ "width": 8, "height": 8, "tiles": page(lit) });
    let mut pages = sequencer(&[1, 9]);
    pages["pagesX"] = json!(2);
    pages["advanceSteps"] = json!(4);
    pages["pages"] = json!([
        { "x": 1, "y": 1, "tiles": page(&[1, 9]) },
        { "x": 2, "y": 1, "tiles": page(&[20, 21, 22]) },
    ]);
    let tap = |tile: usize, kind: &str| json!({ "tile": tile, "kind": kind });
    let looper = json!({
        "mode": "play", "lengthSteps": 5,
        "steps": [
            [tap(3, "press")], [tap(9, "press")], [tap(3, "release")], [tap(9, "release")], []
        ],
    });
    let loop_config = json!({ "mode": "play", "lengthSteps": 5 });
    let glider = json!({ "cells": page(&[1, 10, 16, 17, 18]) });
    for (layer, id, config, state) in [
        (
            SCAN,
            "sequencer",
            Value::Null,
            Some(sequencer(&[0, 9, 18, 27, 36, 45, 54, 63])),
        ),
        (WORLD, "life", glider, None),
        (LOOPER, "looper", loop_config, Some(looper)),
        (PATTERN, "euclid", Value::Null, None),
        (
            PAGES,
            "sequencer",
            json!({ "pagesX": 2, "advanceSteps": 4 }),
            Some(pages),
        ),
    ] {
        runner.select_layer_behavior(layer, id).unwrap();
        let behavior = platform_core::get_native_behavior(id).unwrap();
        runner
            .replace_layer_engine_with_config(layer, behavior, config.clone(), state)
            .unwrap();
        if !config.is_null() {
            runner.layers[layer].behavior_config = config;
        }
        let link = &mut runner.layers[layer].link;
        link.scan_mode = if layer == SCAN {
            ScanMode::Scanning
        } else {
            ScanMode::None
        };
        link.scan_axis = ScanAxis::Columns;
        link.scan_unit = "1/8".into();
        link.activate.slot = layer;
        link.deactivate.slot = layer;
        link.stable.slot = layer;
        runner.transport.layer_algorithm_step_pulses[layer] = STEPS[layer];
        runner.instruments[layer].note_behavior = NoteBehavior::Hold;
    }
    for layer in EMPTY..runner.layers.len() {
        runner.select_layer_behavior(layer, "none").unwrap();
    }
    runner.refresh_all_layer_links();
    runner.rebuild_menu();
    runner
}

fn playing() -> NativeRunner {
    let mut runner = band();
    press_play(&mut runner);
    runner
}

/// Taps the Play button: Pause, or Play again.
fn play_key(runner: &mut NativeRunner) {
    for pressed in [true, false] {
        device_input(runner, json!({ "type": "button_s", "pressed": pressed }));
    }
}

fn set_launch_at(runner: &mut NativeRunner, to: ChangeAt) {
    runner.catch_up_menu();
    set_menu_enum(runner, "play.launch.launchAt", to.wire_name());
    assert_eq!(runner.launch_at, to);
}

fn run_to(runner: &mut NativeRunner, pulse: u64) -> Vec<RunnerMessage> {
    let mut messages = Vec::new();
    while runner.transport.current_ppqn_pulse < pulse {
        messages.extend(internal_pulses(runner, 1));
    }
    messages
}

/// Taps `action`'s tile for `layer` on the Launch page and leaves the page.
fn tap(runner: &mut NativeRunner, action: LaunchAction, layer: usize) {
    let column = LaunchAction::ALL
        .iter()
        .position(|one| *one == action)
        .unwrap();
    tap_column(runner, column, layer);
}

fn tap_column(runner: &mut NativeRunner, column: usize, layer: usize) {
    runner.active_play_mode = ActivePlayMode::Page(PlayMode::Launch);
    grid_tap(runner, column, layer);
    runner.active_play_mode = ActivePlayMode::None;
}

fn shift_tap(runner: &mut NativeRunner, action: LaunchAction, layer: usize) {
    held(runner, "button_shift", |runner| tap(runner, action, layer));
}

fn toast(runner: &NativeRunner) -> String {
    let toast = runner.display.toast.as_ref();
    toast.map(|toast| toast.message.clone()).unwrap_or_default()
}

/// Puts `layer`'s steps, line and what it counts off the song, `pulse` being where it starts over.
fn put_off_time(runner: &mut NativeRunner, layer: usize) {
    let pulse = runner.transport.swung_ppqn_pulse;
    runner.start_layer_over(layer, pulse);
    if layer != SCAN {
        runner.layers[layer].engine.start_world_at(2);
    }
    assert!(!runner.layer_is_in_time(layer), "L{}", layer + 1);
}

/// What `layer` shows: its tiles, its line, and the step it plays next.
fn place(runner: &NativeRunner, layer: usize) -> (Vec<bool>, Vec<usize>, u32) {
    let engine = &runner.layers[layer].engine;
    (
        engine.model().unwrap().tiles,
        engine.shown_scan_line().collect(),
        runner.transport.layer_clocks[layer].behavior.pulses,
    )
}

/// The pitches `layer`'s own slot holds, lowest first.
fn held_on(runner: &NativeRunner, layer: usize) -> Vec<u8> {
    let mut held = runner.held_keys.held(layer as u8);
    held.sort_unstable();
    held
}

/// Taps `action` on `layer` and runs to where it comes, at the layer's next step.
fn stop_at_once(runner: &mut NativeRunner, action: LaunchAction, layer: usize) {
    set_launch_at(runner, Step);
    tap(runner, action, layer);
    while runner.play_live.launch[layer].waiting != Default::default() {
        internal_pulses(runner, 1);
    }
}

/// The note-ons of `layer`'s own slot.
fn notes_of(messages: &[RunnerMessage], layer: usize) -> Vec<u8> {
    musical_note_ons(messages)
        .into_iter()
        .filter(|(channel, _)| usize::from(*channel) == layer)
        .map(|(_, note)| note)
        .collect()
}

/// Both runners show and play the same on `layer` from here on for four bars; the notes of the
/// first step may differ, as what sounded before it did.
fn assert_same_from_here(
    one: &mut NativeRunner,
    other: &mut NativeRunner,
    layer: usize,
    case: &str,
) {
    let mut heard = 0;
    for pulse in 0..384 {
        let notes = notes_of(&internal_pulses(one, 1), layer);
        let expected = notes_of(&internal_pulses(other, 1), layer);
        assert_eq!(place(one, layer), place(other, layer), "{case}, {pulse}");
        if pulse > 48 {
            assert_eq!(notes, expected, "{case}, {pulse}");
            assert_eq!(
                held_on(one, layer),
                held_on(other, layer),
                "{case}, {pulse}"
            );
            heard += notes.len();
        }
    }
    assert!(heard > 0, "{case}: nothing heard");
}
