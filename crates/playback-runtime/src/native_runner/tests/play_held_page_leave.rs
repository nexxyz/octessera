use super::*;

fn button(runner: &mut NativeRunner, button: &str, pressed: bool) {
    let _ = device_input(runner, json!({ "type": button, "pressed": pressed }));
}

fn press(runner: &mut NativeRunner, x: usize, y: usize) -> Vec<RunnerMessage> {
    device_input(runner, json!({ "type": "grid_press", "x": x, "y": y }))
}

fn release(runner: &mut NativeRunner, x: usize, y: usize) -> Vec<RunnerMessage> {
    device_input(runner, json!({ "type": "grid_release", "x": x, "y": y }))
}

fn open_musical_page(runner: &mut NativeRunner, row: usize) {
    button(runner, "button_shift", true);
    button(runner, "button_fn", true);
    let _ = press(runner, GRID_WIDTH - 1, row);
    let _ = release(runner, GRID_WIDTH - 1, row);
    button(runner, "button_fn", false);
    button(runner, "button_shift", false);
}

fn fx_runner() -> NativeRunner {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.play_fx_assignments.push(NativePlayFxAssignment {
        x: 3,
        y: 4,
        config: literal_play_fx(
            json!({ "fxType": "stutter", "targetKey": "master", "params": {} }),
        ),
    });
    open_musical_page(&mut runner, 0);
    assert_eq!(runner.active_play_mode, ActivePlayMode::Page(PlayMode::Fx));
    runner
}

fn stops(messages: &[RunnerMessage]) -> Vec<String> {
    messages
        .iter()
        .filter_map(|message| match message {
            RunnerMessage::PlatformEffects { effects } => Some(effects),
            _ => None,
        })
        .flatten()
        .filter_map(|effect| match effect {
            RuntimePlatformEffect::AudioCommand {
                command: RuntimeAudioCommand::MomentaryFxStop { id, .. },
            } => Some(id.clone()),
            _ => None,
        })
        .collect()
}

fn assert_release_stops_the_held_fx(leave: impl FnOnce(&mut NativeRunner)) {
    let mut runner = fx_runner();
    let _ = press(&mut runner, 3, 4);
    assert_eq!(runner.active_play_fx.len(), 1);

    leave(&mut runner);
    assert_ne!(runner.active_play_mode, ActivePlayMode::Page(PlayMode::Fx));

    let messages = release(&mut runner, 3, 4);
    assert_eq!(stops(&messages), vec!["momentary-fx:3:4".to_string()]);
    assert!(runner.active_play_fx.is_empty());
}

#[test]
fn a_held_play_fx_stops_on_release_after_fn_layer_select() {
    assert_release_stops_the_held_fx(|runner| {
        button(runner, "button_fn", true);
        let _ = press(runner, 0, 2);
        let _ = release(runner, 0, 2);
        button(runner, "button_fn", false);
    });
}

#[test]
fn a_held_play_fx_stops_on_release_after_back() {
    assert_release_stops_the_held_fx(|runner| button(runner, "button_a", true));
}

#[test]
fn a_held_play_fx_stops_on_release_after_a_page_switch() {
    assert_release_stops_the_held_fx(|runner| {
        button(runner, "button_fn", true);
        let _ = press(runner, GRID_WIDTH - 1, 0);
        let _ = release(runner, GRID_WIDTH - 1, 0);
        button(runner, "button_fn", false);
        assert_eq!(runner.active_play_mode, ActivePlayMode::Page(PlayMode::Mix));
    });
}

/// Empty Patch, like every patch load, ends a held Play FX at once; its finger-up ends nothing.
#[test]
fn empty_patch_ends_a_held_play_fx() {
    let mut runner = fx_runner();
    let _ = press(&mut runner, 3, 4);

    let _ = runner.outbox.drain_audio_commands();
    runner.clear_patch_state().unwrap();
    assert!(runner.active_play_fx.is_empty());
    assert!(runner
        .outbox
        .drain_audio_commands()
        .iter()
        .any(|command| matches!(
            command,
            RuntimeAudioCommand::MomentaryFxStop { id, .. } if id == "momentary-fx:3:4"
        )));

    assert!(stops(&release(&mut runner, 3, 4)).is_empty());
}

#[test]
fn a_held_xy_touch_ends_on_release_after_a_page_switch() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner
        .menu
        .set_enum_value_for_key("play.xy.release", "reset-center");
    runner
        .apply_or_schedule_menu_key("play.xy.release")
        .unwrap();
    open_musical_page(&mut runner, 1);
    assert_eq!(runner.active_play_mode, ActivePlayMode::Page(PlayMode::Xy));

    let _ = press(&mut runner, 6, 5);
    assert!(runner.xy.touch.active);
    button(&mut runner, "button_fn", true);
    let _ = press(&mut runner, GRID_WIDTH - 1, 0);
    let _ = release(&mut runner, GRID_WIDTH - 1, 0);
    button(&mut runner, "button_fn", false);
    assert_eq!(runner.active_play_mode, ActivePlayMode::Page(PlayMode::Mix));
    assert!(
        runner.xy.touch.active,
        "another tile's release keeps the hold"
    );

    let _ = release(&mut runner, 6, 5);
    assert!(!runner.xy.touch.active);
    assert_eq!(
        (runner.xy.touch.display_x, runner.xy.touch.display_y),
        (0.5, 0.5)
    );
}

fn open_confirm_dialog(runner: &mut NativeRunner) {
    assert!(runner.menu.focus_item_key("default.save"));
    let _ = device_input(runner, json!({ "type": "encoder_press", "id": "main" }));
    assert!(runner.display.confirm_dialog.is_some());
}

#[test]
fn a_held_play_fx_stops_on_release_while_a_confirm_dialog_is_open() {
    let mut runner = fx_runner();
    let _ = press(&mut runner, 3, 4);
    open_confirm_dialog(&mut runner);

    let messages = release(&mut runner, 3, 4);
    assert_eq!(stops(&messages), vec!["momentary-fx:3:4".to_string()]);
    assert!(runner.active_play_fx.is_empty());
    assert!(runner.display.confirm_dialog.is_some());
}

#[test]
fn a_held_keys_note_ends_on_release_while_a_confirm_dialog_is_open() {
    let mut runner = NativeRunner::new(NativeRunnerConfig {
        behavior_id: "keys".into(),
        ..NativeRunnerConfig::default()
    })
    .unwrap();
    runner.instruments[0].note_off_cuts = true;
    assert!(musical_note_ons(&press(&mut runner, 2, 3))
        .iter()
        .any(|(_, note)| *note > 0));
    open_confirm_dialog(&mut runner);

    let messages = release(&mut runner, 2, 3);
    assert!(messages.iter().any(|message| matches!(
        message,
        RunnerMessage::MusicalEvents { events }
            if events.iter().any(|event| matches!(event, platform_core::MusicalEvent::NoteOff { .. }))
    )));
    assert!(runner.display.confirm_dialog.is_some());
}

#[test]
fn a_fn_page_pick_that_changes_the_page_marks_the_patch_for_saving() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    let (mode, marks) = (runner.play_mode, runner.fast_autosave_marks);
    button(&mut runner, "button_fn", true);
    let _ = press(&mut runner, GRID_WIDTH - 1, 1);
    let _ = release(&mut runner, GRID_WIDTH - 1, 1);
    button(&mut runner, "button_fn", false);
    assert_ne!(runner.play_mode, mode);
    assert!(runner.fast_autosave_marks > marks);
}

fn with_drum_slot(mut runner: NativeRunner) -> NativeRunner {
    runner.instruments[1].kind = InstrumentType::Drum;
    runner
}

fn enter_drum_assign(runner: &mut NativeRunner) {
    runner
        .execute_menu_action(crate::native_menu::NativeMenuAction::PlatformEffect(
            crate::native_menu::PlatformAction::DrumAssign { slot: 1, voice: 0 },
        ))
        .unwrap();
    assert!(matches!(
        runner.grid_assign,
        Some(GridAssign::Drum { slot: 1, .. })
    ));
}

#[test]
fn a_held_play_fx_stops_on_release_while_a_drum_assignment_waits() {
    let mut runner = with_drum_slot(fx_runner());
    let _ = press(&mut runner, 3, 4);
    assert_eq!(runner.active_play_fx.len(), 1);
    enter_drum_assign(&mut runner);

    let messages = release(&mut runner, 3, 4);
    assert_eq!(stops(&messages), vec!["momentary-fx:3:4".to_string()]);
    assert!(runner.active_play_fx.is_empty());
}

#[test]
fn a_held_xy_touch_ends_on_release_while_a_drum_assignment_waits() {
    let mut runner = with_drum_slot(NativeRunner::new(NativeRunnerConfig::default()).unwrap());
    open_musical_page(&mut runner, 1);
    let _ = press(&mut runner, 6, 5);
    assert!(runner.xy.touch.active);
    enter_drum_assign(&mut runner);

    let _ = release(&mut runner, 6, 5);
    assert!(!runner.xy.touch.active);
    assert_eq!(runner.play_live.xy_held_tile, None);
}
