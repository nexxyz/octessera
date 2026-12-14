use super::*;

/// Reset starts the world over and keeps the layer's settings, including ones a loaded patch
/// holds only in the saved behavior state.
#[test]
fn build_reset_keeps_settings_held_only_in_the_behavior_state() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    select_behavior(&mut runner, "raindrops");
    let behavior = platform_core::get_native_behavior("raindrops").unwrap();
    runner
        .replace_layer_engine_with_config(
            0,
            behavior,
            json!({ "splashRadius": 6, "autoDropInterval": 5 }),
            None,
        )
        .unwrap();
    runner.set_layer_behavior_config(0, "raindrops", json!({}));

    runner
        .execute_menu_action(NativeMenuAction::ResetBehavior)
        .unwrap();

    let state = runner.serialized_state_for_layer(0).unwrap();
    assert_eq!(state["splashRadius"], 6);
    assert_eq!(state["autoDropInterval"], 5);
}

/// A setting changed since the config was saved, here Gravity Dir flipped by Invert Gravity,
/// is what Reset keeps, and the Gravity Dir row shows it.
#[test]
fn build_reset_keeps_a_setting_flipped_by_an_action() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner
        .execute_menu_action(NativeMenuAction::SelectBehavior("gravity".into()))
        .unwrap();
    let dir =
        |runner: &NativeRunner| runner.serialized_state_for_layer(0).unwrap()["gravityDir"].clone();
    let before = dir(&runner);
    runner
        .execute_menu_action(NativeMenuAction::BehaviorAction("invertGravity".into()))
        .unwrap();
    let flipped = dir(&runner);
    assert_ne!(flipped, before);
    let row = "layers.0.build.behaviorConfig.gravityDir";
    assert_eq!(runner.menu.value_for_key(row).as_deref(), flipped.as_str());

    runner
        .execute_menu_action(NativeMenuAction::ResetBehavior)
        .unwrap();

    assert_eq!(dir(&runner), flipped);
    assert_eq!(runner.layer_behavior_config(0)["gravityDir"], flipped);
    runner.rebuild_menu();
    assert_eq!(
        runner
            .menu
            .value_for_key("layers.0.build.behaviorConfig.gravityDir")
            .map(serde_json::Value::from),
        flipped.as_str().map(serde_json::Value::from)
    );
}
