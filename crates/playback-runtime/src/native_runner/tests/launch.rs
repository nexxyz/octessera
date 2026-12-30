//! The Launch page: Pause, Restart and Sync of a layer, its behavior or its scan from the page, an Aux
//! click and a Faders tile, on layers of every kind, and what waits for Launch At.

use super::audio_restart_persistence::back;
use super::in_place_menu_actions::press_key;
use super::midi_note_in::press_play;
use super::step_landing::pulse_by_pulse;
use super::tempo_modulation::{map_cc, send_cc, set_menu_enum, set_menu_number};
use super::*;
use crate::native_runner::launch::{LaunchAction, PartAction, WaitingPresses};
use LaunchAction::{
    PauseBehavior, PauseLayer, PauseScan, RestartBehavior, RestartLayer, RestartScan, SyncBehavior,
    SyncLayer, SyncScan,
};
use LaunchAt::{Bar, Beat, Step};

mod counts;
mod held_notes;
mod held_through_restart;
mod landing;
mod loop_jumps;
mod loop_recording;
mod one_part;
mod page;
mod pause;
mod queued;
mod settings;
mod shared_notes;
mod still_edits;
mod sync;
mod together;

const SCAN: usize = 0;
const WORLD: usize = 1;
const LOOPER: usize = 2;
const PATTERN: usize = 3;
const PAGES: usize = 4;
const EMPTY: usize = 5;
const LAYERS: [usize; 5] = [SCAN, WORLD, LOOPER, PATTERN, PAGES];
const STEPS: [u32; 5] = [12, 8, 6, 12, 12];
const NOTHING: [WaitingPresses; GRID_HEIGHT] = [[None; 2]; GRID_HEIGHT];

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

fn set_launch_at(runner: &mut NativeRunner, to: LaunchAt) {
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

/// Taps `action`'s tile for `layer` on the Launch page, with Shift for a Sync, and leaves the page.
fn tap(runner: &mut NativeRunner, action: LaunchAction, layer: usize) {
    let at = LaunchAction::ALL
        .iter()
        .position(|one| *one == action)
        .unwrap();
    if at < 6 {
        tap_column(runner, at, layer);
    } else {
        held(runner, "button_shift", |runner| {
            tap_column(runner, at - 3, layer);
        });
    }
}

fn tap_column(runner: &mut NativeRunner, column: usize, layer: usize) {
    runner.active_play_mode = ActivePlayMode::Page(PlayMode::Launch);
    grid_tap(runner, column, layer);
    runner.active_play_mode = ActivePlayMode::None;
}

/// Taps `action`'s tile for `layer` while the All tile is down.
fn tap_with_all(runner: &mut NativeRunner, action: LaunchAction, layer: usize) {
    runner.active_play_mode = ActivePlayMode::Page(PlayMode::Launch);
    device_input(runner, json!({ "type": "grid_press", "x": 7, "y": 7 }));
    tap(runner, action, layer);
    runner.active_play_mode = ActivePlayMode::Page(PlayMode::Launch);
    device_input(runner, json!({ "type": "grid_release", "x": 7, "y": 7 }));
    runner.active_play_mode = ActivePlayMode::None;
}

/// Picks the rate of `column` for `layer` on the Rate page, or with `scan` its Scan Unit.
fn tap_rate(runner: &mut NativeRunner, column: usize, layer: usize, scan: bool) {
    runner.active_play_mode = ActivePlayMode::Page(PlayMode::Rate);
    if scan {
        held(runner, "button_shift", |runner| {
            grid_tap(runner, column, layer);
        });
    } else {
        grid_tap(runner, column, layer);
    }
    runner.active_play_mode = ActivePlayMode::None;
}

fn paused(runner: &NativeRunner, layer: usize) -> bool {
    runner.transport.layer_clocks[layer].paused()
}

/// Whether what `clock` moves on `layer` is paused.
fn part_paused(runner: &NativeRunner, layer: usize, clock: LayerClock) -> bool {
    runner.transport.layer_clocks[layer].count(clock).paused
}

fn waits(runner: &NativeRunner, layer: usize) -> bool {
    runner.play_live.waiting_presses[layer] != [None; 2]
}

fn in_time(runner: &NativeRunner, layer: usize) -> bool {
    !runner.launch_is_out_of_time(SyncLayer, layer)
}

fn toast(runner: &NativeRunner) -> String {
    let toast = runner.display.toast.as_ref();
    toast.map(|toast| toast.message.clone()).unwrap_or_default()
}

/// Starts both parts of `layer` over between two of the song's steps.
fn put_off_time(runner: &mut NativeRunner, layer: usize) {
    for clock in LayerClock::ALL {
        runner.start_clock_over(layer, clock);
    }
    assert!(!in_time(runner, layer), "L{}", layer + 1);
}

/// What `layer` shows: its tiles, its line, and the pulses to its next step that plays notes.
fn place(runner: &NativeRunner, layer: usize) -> (Vec<bool>, Vec<usize>, Option<u64>) {
    let engine = &runner.layers[layer].engine;
    let next = runner.note_step_pulses(layer);
    (
        engine.model().unwrap().tiles,
        engine.shown_scan_line().collect(),
        next.map(|(_, next)| next - runner.transport.swung_ppqn_pulse),
    )
}

/// A MIDI key for a dark tile, on none the loop
/// taps, of `layer` that plays another pitch than the finger's tile (6, 5).
fn key_beside_the_finger(runner: &NativeRunner, layer: usize) -> u8 {
    let engine = &runner.layers[layer].engine;
    let finger = 5 * GRID_WIDTH + 6;
    let dark = engine
        .model()
        .unwrap()
        .tiles
        .iter()
        .map(|lit| !lit)
        .collect::<Vec<_>>();
    (0..127)
        .find(|note| {
            let tile = engine.tile_for_note(*note);
            tile.is_some_and(|tile| {
                dark[tile] && (2..4).contains(&(tile / GRID_WIDTH)) && tile != finger
            })
        })
        .expect("a dark tile")
}

/// The pitches `layer`'s own slot holds, lowest first.
fn held_on(runner: &NativeRunner, layer: usize) -> Vec<u8> {
    let mut held = runner.held_keys.held(layer as u8);
    held.sort_unstable();
    held
}

/// Taps `action` on `layer` and runs to where it comes, at the layer's next step.
fn tap_and_land(runner: &mut NativeRunner, action: LaunchAction, layer: usize) {
    set_launch_at(runner, Step);
    tap(runner, action, layer);
    while waits(runner, layer) {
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
