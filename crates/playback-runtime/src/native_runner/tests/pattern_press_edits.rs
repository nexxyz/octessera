//! A press on a pattern layer adds or removes a hit that stays in the pattern; it sounds at once
//! only with Note Preview on, and otherwise when the scan reaches it.

use super::*;

fn groove_runner(note_preview: bool) -> NativeRunner {
    let mut runner = NativeRunner::new(NativeRunnerConfig {
        behavior_id: "life".into(),
        ..NativeRunnerConfig::default()
    })
    .unwrap();
    runner.select_behavior("groove").unwrap();
    runner.rebuild_menu();
    if !note_preview {
        runner
            .edit_menu_key("layers.0.link.notePreview", -1)
            .unwrap();
    }
    assert_eq!(runner.layers[0].link.scan_mode, ScanMode::Scanning);
    assert_eq!(runner.layers[0].link.note_preview, note_preview);
    runner.transport.transport = RuntimeTransportState::Playing;
    runner
}

fn step_note_ons(runner: &mut NativeRunner) -> usize {
    let pulses = runner.layer_step_rate_pulses(0);
    musical_note_ons(&internal_pulses(runner, pulses)).len()
}

fn pattern_edits(runner: &NativeRunner) -> Value {
    runner.serialized_state_for_layer(0).unwrap()["edits"].clone()
}

/// On a scanning Groove layer a hit pressed into an empty row sounds at once only with Note
/// Preview on. Either way nothing more sounds until the scan reaches it, and from then on the scan
/// plays it each time it passes: one note more than the same layer unpressed, on those steps only.
#[test]
fn a_pressed_hit_previews_only_with_note_preview_and_then_plays_on_the_scan() {
    for note_preview in [true, false] {
        let mut pressed = groove_runner(note_preview);
        let mut plain = groove_runner(note_preview);
        step_note_ons(&mut pressed);
        step_note_ons(&mut plain);
        let press = device_input(
            &mut pressed,
            json!({ "type": "grid_press", "x": 6, "y": 7 }),
        );
        device_input(
            &mut pressed,
            json!({ "type": "grid_release", "x": 6, "y": 7 }),
        );
        assert_eq!(
            musical_note_ons(&press).len(),
            usize::from(note_preview),
            "Note Preview {note_preview}"
        );
        let extra = (0..2 * GRID_WIDTH)
            .map(|_| step_note_ons(&mut pressed) as i64 - step_note_ons(&mut plain) as i64)
            .collect::<Vec<_>>();
        let label = format!("Note Preview {note_preview}: {extra:?}");
        assert_eq!(extra[0], 0, "{label}");
        assert!(extra.iter().all(|notes| (0..=1).contains(notes)), "{label}");
        assert!(extra.iter().sum::<i64>() >= 2, "{label}");
    }
}

fn turn_setting(runner: &mut NativeRunner, field: &str) {
    let key = runner.behavior_setting_key(0, field);
    assert!(runner.menu.focus_item_key(&key), "{key}");
    runner.menu.state.editing = true;
    turn_main(runner, 1);
    runner.menu.state.editing = false;
}

/// A Pattern change, Restart Layer and Shift + Back keep the pressed edits; a Cycle change and a
/// new behavior pick clear them.
#[test]
fn settings_and_restarts_keep_pattern_edits_and_a_new_pick_clears_them() {
    let mut runner = groove_runner(true);
    grid_tap(&mut runner, 6, 7);
    let edits = pattern_edits(&runner);
    assert_eq!(edits.as_array().map(Vec::len), Some(1), "{edits}");

    turn_setting(&mut runner, "pattern");
    assert_ne!(runner.serialized_state_for_layer(0).unwrap()["pattern"], 41);
    assert_eq!(pattern_edits(&runner), edits);

    turn_setting(&mut runner, "cycleLength");
    assert_eq!(
        runner.serialized_state_for_layer(0).unwrap()["cycleLength"],
        17
    );
    assert_eq!(pattern_edits(&runner), Value::Null);

    internal_pulses(&mut runner, 48);
    grid_tap(&mut runner, 6, 7);
    let edits = pattern_edits(&runner);
    assert_eq!(edits.as_array().map(Vec::len), Some(1), "{edits}");
    super::in_place_menu_actions::press_key(&mut runner, "behavior.restart");
    assert_eq!(pattern_edits(&runner), edits);
    held(&mut runner, "button_shift", |runner| {
        device_input(runner, json!({ "type": "button_a", "pressed": true }));
    });
    assert_eq!(pattern_edits(&runner), edits);

    runner.select_behavior("breaks").unwrap();
    runner.select_behavior("groove").unwrap();
    assert_eq!(pattern_edits(&runner), Value::Null);
}
