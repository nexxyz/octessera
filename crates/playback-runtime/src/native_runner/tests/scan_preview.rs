//! Note Preview on a scanning layer: the line, not the lit tile, holds a scan's notes, so a press
//! previews its tile until the finger lets go.

use super::key_model::words;
use super::scan_events::{scan_runner, set_actions, step};
use super::*;

/// A Hold Sequencer scan with Note Preview on, playing or stopped: pressing a dark tile lights it
/// and plays its note, and letting go ends that note while the tile stays lit.
#[test]
fn a_previewed_press_on_a_scan_ends_on_finger_up() {
    for playing in [true, false] {
        let mut runner = scan_runner("hold", &[]);
        set_actions(&mut runner, 0, [TriggerAction::NoteOn; 3]);
        runner.layers[0].link.note_preview = true;
        runner.refresh_active_interpretation_profile();
        if !playing {
            runner.transport.transport = RuntimeTransportState::Stopped;
        }
        let press = device_input(&mut runner, json!({ "type": "grid_press", "x": 3, "y": 2 }));
        let on = words(&press, false);
        assert_eq!(on.len(), 1, "playing {playing}: {on:?}");
        let release = device_input(
            &mut runner,
            json!({ "type": "grid_release", "x": 3, "y": 2 }),
        );
        assert_eq!(
            words(&release, false),
            [on[0].replace('+', "-")],
            "playing {playing}"
        );
        assert_eq!(runner.held_keys.held_count(), 0, "playing {playing}");
        assert!(runner.layers[0].engine.model().unwrap().tiles[2 * GRID_WIDTH + 3]);
    }
}

const ON_OFF: [TriggerAction; 3] = [
    TriggerAction::NoteOn,
    TriggerAction::None,
    TriggerAction::NoteOff,
];

/// Row 2 lit at columns 5-6 on one pitch: a finger held on (2, 2) while the line strikes the run
/// lets go without ending the line's note, which ends at the run's own Off.
#[test]
fn a_finger_up_leaves_the_lines_own_note_of_the_same_key() {
    let mut runner = scan_runner("hold", &[5, 6]);
    set_actions(&mut runner, 0, ON_OFF);
    runner.layers[0].link.note_preview = true;
    runner.refresh_active_interpretation_profile();
    for _ in 0..4 {
        step(&mut runner);
    }
    let press = device_input(&mut runner, json!({ "type": "grid_press", "x": 2, "y": 2 }));
    let note = words(&press, false)[0].trim_start_matches('+').to_string();
    step(&mut runner);
    assert!(step(&mut runner).contains(&format!("+{note}")));
    let release = device_input(
        &mut runner,
        json!({ "type": "grid_release", "x": 2, "y": 2 }),
    );
    assert!(words(&release, false).is_empty(), "{release:?}");
    assert!(step(&mut runner).is_empty());
    assert_eq!(step(&mut runner), [format!("-{note}")]);
    assert_eq!(runner.held_keys.held_count(), 0);
}

/// Turning Note Preview off while a finger is down drains the previewed note, and the finger-up
/// then ends nothing more.
#[test]
fn a_finger_up_after_note_preview_turned_off_plays_nothing() {
    let mut runner = scan_runner("hold", &[]);
    set_actions(&mut runner, 0, ON_OFF);
    runner.layers[0].link.note_preview = true;
    runner.refresh_active_interpretation_profile();
    let press = device_input(&mut runner, json!({ "type": "grid_press", "x": 3, "y": 2 }));
    let on = words(&press, false);
    runner.menu.rebuild(runner.menu_config());
    runner
        .edit_menu_key("layers.0.link.notePreview", -1)
        .unwrap();
    let drained = words(&runner.messages_without_snapshot().unwrap(), false);
    assert_eq!(drained, [on[0].replace('+', "-")]);
    let release = device_input(
        &mut runner,
        json!({ "type": "grid_release", "x": 3, "y": 2 }),
    );
    assert!(words(&release, false).is_empty(), "{release:?}");
    assert!(runner.layers[0].engine.previews_nothing());
}

/// Keys scanning with Note Preview on: a press's release darkens its tile and plays its own Off,
/// so letting go ends the note once.
#[test]
fn a_keys_finger_up_on_a_scan_ends_its_note_once() {
    let mut runner = scan_runner("hold", &[]);
    runner
        .replace_layer_engine_with_config(0, NativeBehavior::Keys, Value::Null, None)
        .unwrap();
    set_actions(&mut runner, 0, ON_OFF);
    runner.layers[0].link.note_preview = true;
    runner.refresh_active_interpretation_profile();
    let press = device_input(&mut runner, json!({ "type": "grid_press", "x": 3, "y": 2 }));
    let on = words(&press, false);
    assert_eq!(on.len(), 1, "{on:?}");
    assert!(runner.layers[0].engine.previews_nothing());
    let release = device_input(
        &mut runner,
        json!({ "type": "grid_release", "x": 3, "y": 2 }),
    );
    assert_eq!(words(&release, false), [on[0].replace('+', "-")]);
}
