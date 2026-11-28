use super::*;

#[test]
pub(crate) fn fn_left_column_selects_layers_while_in_play_overlay_and_exits_overlay() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.active_play_mode = ActivePlayMode::Page(PlayMode::Fx);
    runner.display.ui.fn_held = true;

    device_input(&mut runner, json!({ "type": "grid_press", "x": 0, "y": 1 }));

    assert_eq!(runner.active_layer_index, 1);
    assert_eq!(runner.active_play_mode, ActivePlayMode::None);
}
