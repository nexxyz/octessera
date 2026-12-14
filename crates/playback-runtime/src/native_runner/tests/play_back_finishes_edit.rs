use super::*;

fn button(runner: &mut NativeRunner, name: &str, pressed: bool) {
    device_input(runner, json!({ "type": name, "pressed": pressed }));
}

#[test]
fn back_that_only_finishes_an_edit_keeps_the_play_page() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    button(&mut runner, "button_shift", true);
    button(&mut runner, "button_fn", true);
    grid_tap(&mut runner, GRID_WIDTH - 1, 0);
    button(&mut runner, "button_fn", false);
    button(&mut runner, "button_shift", false);
    assert_eq!(runner.active_play_mode, ActivePlayMode::Page(PlayMode::Fx));

    assert!(runner.menu.focus_item_key("play.fx.type"));
    device_input(
        &mut runner,
        json!({ "type": "encoder_press", "id": "main" }),
    );
    assert!(runner.menu.state.editing);

    button(&mut runner, "button_a", true);
    button(&mut runner, "button_a", false);
    assert!(!runner.menu.state.editing);
    assert_eq!(runner.active_play_mode, ActivePlayMode::Page(PlayMode::Fx));

    button(&mut runner, "button_a", true);
    assert_eq!(runner.active_play_mode, ActivePlayMode::None);
}
