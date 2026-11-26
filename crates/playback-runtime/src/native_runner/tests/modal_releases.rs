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

/// A Keys press held when a confirm dialog opens ends its note on release; a press the dialog
/// took plays nothing when let go.
#[test]
fn a_release_under_a_confirm_dialog_ends_only_the_grids_own_press() {
    let mut runner = keys_layers(true);
    let press = device_input(&mut runner, json!({ "type": "grid_press", "x": 0, "y": 2 }));
    let on = words(&press, false);
    runner.display.confirm_dialog = Some(NativeConfirmDialog {
        title: "Confirm".into(),
        lines: Vec::new(),
        options: vec!["Back".into()],
        cursor: 0,
        action: NativeMenuAction::NavigateBack,
        cancel_toast: None,
        confirm_before_execute: false,
    });
    let release = device_input(
        &mut runner,
        json!({ "type": "grid_release", "x": 0, "y": 2 }),
    );
    assert_eq!(words(&release, false), [on[0].replace('+', "-")]);
    device_input(&mut runner, json!({ "type": "grid_press", "x": 4, "y": 2 }));
    let eaten = device_input(
        &mut runner,
        json!({ "type": "grid_release", "x": 4, "y": 2 }),
    );
    assert!(words(&eaten, false).is_empty(), "{eaten:?}");
    assert_eq!(runner.held_keys.held_count(), 0);
    assert!(runner.display.confirm_dialog.is_some());
}

/// A modifier pressed while a tile is held is consumed by the tile's release, so its hint never
/// pops up.
#[test]
fn a_grid_release_consumes_a_modifier_held_since_the_press() {
    for modifiers in [
        &["button_shift"][..],
        &["button_fn"],
        &["button_shift", "button_fn"],
    ] {
        let mut runner = keys_layers(true);
        device_input(&mut runner, json!({ "type": "grid_press", "x": 0, "y": 2 }));
        for modifier in modifiers {
            device_input(&mut runner, json!({ "type": modifier, "pressed": true }));
        }
        device_input(
            &mut runner,
            json!({ "type": "grid_release", "x": 0, "y": 2 }),
        );
        assert!(
            runner.display.modifier_hint_started_at.is_none(),
            "{modifiers:?}"
        );
    }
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
