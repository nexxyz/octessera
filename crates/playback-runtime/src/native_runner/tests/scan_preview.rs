//! Note Preview on a scanning layer: the line, not the lit tile, holds a scan's notes, so a press
//! previews its tile until the finger lets go.

use super::key_model::words;
use super::scan_events::{scan_runner, set_actions};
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
