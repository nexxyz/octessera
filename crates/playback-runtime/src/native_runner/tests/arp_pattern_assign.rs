//! Arp > Pattern from the device: Mode Custom shows Pattern in place of Octaves, its Assign takes
//! the grid, a tap steps a step's tile through its variants to a rest and a tap on another row
//! moves the step, Back leaves, the grid shows each step's variant color with the steps past
//! Length dimmed and, while the Arp plays, the step it played; the pattern saves with the patch.

use super::in_place_menu_actions::press_key;
use super::midi_note_in::{keyboard_runner, send_note};
use super::*;
use crate::native_runner::link_arp_pattern::PatternStep;
use platform_core::palette::{BLACK, BLUE, GREEN, MAGENTA, WHITE, YELLOW};
use StepVariant::{Flat, FlatOctave, Note, Octave};

const MODE: &str = "layers.0.link.arp.mode";
const ASSIGN: &str = "layers.0.link.arp.assign";

fn set_mode(runner: &mut NativeRunner, mode: &str) {
    assert!(runner.menu.set_enum_value_for_key(MODE, mode), "{mode}");
    runner.apply_or_schedule_menu_key(MODE).unwrap();
}

fn back(runner: &mut NativeRunner) {
    device_input(runner, json!({ "type": "button_a", "pressed": true }));
    device_input(runner, json!({ "type": "button_a", "pressed": false }));
}

fn step(runner: &NativeRunner, column: usize) -> Option<(u8, StepVariant)> {
    runner.layers[0].link.arp.pattern.steps[column].map(|step| (step.degree, step.variant))
}

fn color(runner: &NativeRunner, x: usize, y: usize) -> Value {
    led_tiles(&runner.snapshot().unwrap())[display_index(x, y)].clone()
}

/// A Custom layer with its Pattern's Assign entered from its menu row.
fn assigning(mut runner: NativeRunner) -> NativeRunner {
    set_mode(&mut runner, "custom");
    press_key(&mut runner, ASSIGN);
    assert_eq!(runner.grid_assign, Some(GridAssign::ArpPattern(0)));
    runner
}

#[test]
fn custom_shows_the_pattern_rows_in_place_of_octaves() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    let shown = |runner: &NativeRunner, field: &str| {
        let key = format!("layers.0.link.arp.{field}");
        runner.menu.item_for_key(&key).is_some()
    };
    let rows = ["octaveSpread", "assign", "direction", "length"];
    assert_eq!(
        rows.map(|row| shown(&runner, row)),
        [true, false, false, false]
    );
    set_mode(&mut runner, "custom");
    assert_eq!(
        rows.map(|row| shown(&runner, row)),
        [false, true, true, true]
    );
    set_mode(&mut runner, "up");
    assert_eq!(
        rows.map(|row| shown(&runner, row)),
        [true, false, false, false]
    );
    assert!(runner.apply_param_binding_value(MODE, json!("custom"), &mut Default::default()));
    assert_eq!(
        rows.map(|row| shown(&runner, row)),
        [false, true, true, true]
    );
}

/// A tap on a step's tile steps it note, +oct, -1, -1 +oct, rest; a tap on a rest's column or on
/// another row puts the step there as it is. Back leaves Assign where the menu was, and taps
/// after it edit nothing.
#[test]
fn taps_cycle_a_step_and_move_it_and_back_leaves() {
    let mut runner = assigning(NativeRunner::new(NativeRunnerConfig::default()).unwrap());
    assert_eq!(
        runner.display.toast.as_ref().unwrap().message,
        "L1: press tiles to assign"
    );
    assert_eq!(step(&runner, 2), Some((3, Note)), "the default rising run");
    let cycle = (0..5)
        .map(|_| {
            grid_tap(&mut runner, 2, 2);
            step(&runner, 2)
        })
        .collect::<Vec<_>>();
    assert_eq!(
        cycle,
        [
            Some((3, Octave)),
            Some((3, Flat)),
            Some((3, FlatOctave)),
            None,
            Some((3, Note))
        ]
    );
    grid_tap(&mut runner, 2, 2);
    grid_tap(&mut runner, 2, 6);
    assert_eq!(
        step(&runner, 2),
        Some((7, Note)),
        "another row moves the step"
    );
    assert_eq!(step(&runner, 6), Some((7, Note)), "other steps stay");

    let path = runner.menu.state.stack.clone();
    back(&mut runner);
    assert_eq!(runner.grid_assign, None);
    assert_eq!(runner.menu.state.stack, path);
    grid_tap(&mut runner, 2, 0);
    assert_eq!(step(&runner, 2), Some((7, Note)));
}

/// Shift puts the pressed tile's next state in every step on its row; Shift+Fn's column is the
/// pressed tile alone, as a step holds one note.
#[test]
fn shift_does_the_row_and_shift_fn_the_tile() {
    let mut runner = assigning(NativeRunner::new(NativeRunnerConfig::default()).unwrap());
    runner.display.ui.shift_held = true;
    grid_tap(&mut runner, 4, 1);
    runner.display.ui.shift_held = false;
    assert!((0..8).all(|column| step(&runner, column) == Some((2, Note))));
    runner.display.ui.combined_modifier_held = true;
    grid_tap(&mut runner, 3, 1);
    runner.display.ui.combined_modifier_held = false;
    assert_eq!(step(&runner, 3), Some((2, Octave)));
    assert!((0..8)
        .filter(|column| *column != 3)
        .all(|column| step(&runner, column) == Some((2, Note))));
}

/// Green note, blue +oct, yellow -1, magenta -1 +oct, a rest dark, and a step past Length a
/// third as bright.
#[test]
fn the_grid_shows_each_steps_variant_and_dims_past_length() {
    let mut runner = assigning(NativeRunner::new(NativeRunnerConfig::default()).unwrap());
    for (column, taps) in [(1, 1), (2, 2), (3, 3), (4, 4)] {
        for _ in 0..taps {
            grid_tap(&mut runner, column, column);
        }
    }
    runner.layers[0].link.arp.pattern.length = 6;
    assert_eq!(color(&runner, 0, 0), led_rgb(GREEN));
    assert_eq!(color(&runner, 1, 1), led_rgb(BLUE));
    assert_eq!(color(&runner, 2, 2), led_rgb(YELLOW));
    assert_eq!(color(&runner, 3, 3), led_rgb(MAGENTA));
    assert_eq!(color(&runner, 4, 4), led_rgb(BLACK), "a rest");
    assert_eq!(
        color(&runner, 6, 6),
        led_rgb(dim_rgb(GREEN, 3)),
        "past Length"
    );
    assert_eq!(color(&runner, 0, 5), led_rgb(BLACK));
}

/// While a key is down the column of the step the Arp played last is lit, its note white; with
/// the key up the marker goes.
#[test]
fn the_grid_marks_the_step_the_arp_played() {
    let mut runner = assigning(keyboard_runner("keys"));
    runner.transport.transport = RuntimeTransportState::Playing;
    let mut played = musical_note_ons(&send_note(&mut runner, [0x90, 60, 90]));
    for _ in 0..24 {
        played.extend(musical_note_ons(&internal_pulses(&mut runner, 1)));
        if played.len() == 2 {
            break;
        }
    }
    assert_eq!(played.len(), 2, "two turns");
    let column = runner.link_arp.pools[0]
        .iter()
        .find_map(|pool| pool.step)
        .unwrap();
    assert_eq!(column, 1);
    assert_eq!(color(&runner, 1, 1), led_rgb(WHITE));
    assert_eq!(color(&runner, 1, 5), led_rgb([24, 24, 24]));
    assert_eq!(color(&runner, 0, 0), led_rgb(GREEN));
    send_note(&mut runner, [0x80, 60, 0]);
    assert_eq!(color(&runner, 1, 1), led_rgb(GREEN));
    assert_eq!(color(&runner, 1, 5), led_rgb(BLACK));
}

/// A turn of another Mode clears the step, so coming back to Custom marks nothing until its
/// next step plays.
#[test]
fn another_modes_turn_clears_the_marked_step() {
    let mut runner = assigning(keyboard_runner("keys"));
    runner.transport.transport = RuntimeTransportState::Playing;
    send_note(&mut runner, [0x90, 60, 90]);
    let step = |runner: &NativeRunner| runner.link_arp.pools[0].iter().find_map(|pool| pool.step);
    assert_eq!(step(&runner), Some(0));
    set_mode(&mut runner, "up");
    internal_pulses(&mut runner, 12);
    assert_eq!(step(&runner), None);
    set_mode(&mut runner, "custom");
    assert_eq!(color(&runner, 1, 5), led_rgb(BLACK));
}

/// The pattern, Direction and Length save with the patch and load back; a patch saved before
/// Custom existed loads the rising run Forward over all eight steps.
#[test]
fn the_pattern_saves_with_the_patch_and_old_patches_load_the_default() {
    let mut runner = assigning(NativeRunner::new(NativeRunnerConfig::default()).unwrap());
    grid_tap(&mut runner, 0, 0);
    grid_tap(&mut runner, 5, 5);
    grid_tap(&mut runner, 5, 5);
    grid_tap(&mut runner, 5, 5);
    grid_tap(&mut runner, 5, 5);
    back(&mut runner);
    for (key, value) in [("direction", json!("ping_pong")), ("length", json!(5))] {
        let key = format!("layers.0.link.arp.{key}");
        assert!(runner.apply_param_binding_value(&key, value, &mut Default::default()));
    }
    let saved = runner.layers[0].link.arp;
    assert_eq!(
        saved.pattern.steps[0],
        Some(PatternStep {
            degree: 1,
            variant: Octave
        })
    );
    assert_eq!(saved.pattern.steps[5], None);

    let documents = split_system_patch_documents(&runner.config_payload()).unwrap();
    let mut reloaded = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    reloaded
        .apply_store_result(RuntimeStoreResult::LoadDefaultResult {
            payload: Some(documents.patch.clone()),
        })
        .unwrap();
    assert_eq!(reloaded.layers[0].link.arp, saved);

    let mut old = documents.patch;
    for layer in old["runtimeConfig"]["layers"].as_array_mut().unwrap() {
        let arp = layer["link"]["arp"].as_object_mut().unwrap();
        for key in ["customSteps", "direction", "length"] {
            arp.remove(key);
        }
    }
    reloaded
        .apply_store_result(RuntimeStoreResult::LoadDefaultResult { payload: Some(old) })
        .unwrap();
    assert_eq!(reloaded.layers[0].link.arp.mode, ArpMode::Custom);
    assert_eq!(
        reloaded.layers[0].link.arp.pattern,
        crate::native_runner::ArpPattern::default()
    );
}
