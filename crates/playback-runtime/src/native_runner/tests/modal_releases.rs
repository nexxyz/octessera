//! A modal that opens while a grid tile is held still lets the tile's release end its note.

use super::key_model::{keys_layers, words};
use super::*;

/// A Keys press on a Hold synth, then System Info opens: letting go ends the note.
#[test]
fn a_release_under_a_modal_ends_the_held_tiles_note() {
    let mut runner = keys_layers(true);
    let press = device_input(&mut runner, json!({ "type": "grid_press", "x": 0, "y": 2 }));
    let on = words(&press, false);
    assert_eq!(on.len(), 1, "{on:?}");
    runner.open_system_info();
    let release = device_input(
        &mut runner,
        json!({ "type": "grid_release", "x": 0, "y": 2 }),
    );
    assert_eq!(words(&release, false), [on[0].replace('+', "-")]);
    assert_eq!(runner.held_keys.held_count(), 0);
    assert!(runner.display.system_info_modal.is_some());
}

/// A Note Preview press on a scanning Hold Sequencer, then System Info opens: letting go still
/// ends the previewed note.
#[test]
fn a_release_under_a_modal_ends_a_scan_preview() {
    let mut runner = super::scan_events::scan_runner("hold", &[]);
    runner.layers[0].link.note_preview = true;
    runner.refresh_active_interpretation_profile();
    let press = device_input(&mut runner, json!({ "type": "grid_press", "x": 3, "y": 2 }));
    let on = words(&press, false);
    assert_eq!(on.len(), 1, "{on:?}");
    runner.open_system_info();
    let release = device_input(
        &mut runner,
        json!({ "type": "grid_release", "x": 3, "y": 2 }),
    );
    assert_eq!(words(&release, false), [on[0].replace('+', "-")]);
    assert_eq!(runner.held_keys.held_count(), 0);
}
