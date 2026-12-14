use super::*;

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

/// A count set but not yet stepped in (Lava Lamp Blob Count, Physarum Agent Count, Pong Paddle
/// Size) is a setting like any other: Reset keeps it, in the config and in the new world.
#[test]
fn build_reset_keeps_a_count_set_before_the_next_step() {
    for (behavior, key, value) in [
        ("lava_lamp", "blobCount", 7),
        ("physarum", "agentCount", 7),
        ("pong", "paddleSize", 4),
    ] {
        let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
        select_behavior(&mut runner, behavior);
        runner
            .apply_layer_behavior_config_deltas(0, &[(key.into(), json!(value))])
            .unwrap();

        runner
            .execute_menu_action(NativeMenuAction::ResetBehavior)
            .unwrap();

        assert_eq!(
            runner.layer_behavior_config(0)[key],
            value,
            "{behavior} config"
        );
        assert_eq!(
            runner.serialized_state_for_layer(0).unwrap()[key],
            value,
            "{behavior} world"
        );
    }
}

/// Reset rebuilds the world from the menu values: an LFO moving a setting at that moment leaves
/// neither the new world nor the config on its value, and keeps acting on top afterwards.
#[test]
fn build_reset_ignores_what_an_lfo_is_doing_to_a_setting() {
    for (behavior, key, min, max, base) in [
        ("lava_lamp", "blobCount", 1.0, 8.0, 3),
        ("lava_lamp", "viscosityPct", 0.0, 100.0, 70),
        ("physarum", "agentCount", 1.0, 32.0, 6),
    ] {
        let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
        select_behavior(&mut runner, behavior);
        runner
            .apply_layer_behavior_config_deltas(0, &[(key.into(), json!(base))])
            .unwrap();
        runner.link_lfos[0].enabled = true;
        runner.link_lfos[0].depth_pct = 100;
        runner.link_lfos[0].target = Some(number_binding(
            &format!("layers.0.build.behaviorConfig.{key}"),
            key,
            min,
            max,
            1.0,
        ));
        runner.send(HostMessage::MidiRealtimeStart).unwrap();
        runner.recompose_lfo_audio(false).unwrap();
        internal_pulses(&mut runner, 5);
        let config_before = runner.layer_behavior_config(0);

        runner
            .execute_menu_action(NativeMenuAction::ResetBehavior)
            .unwrap();

        assert_eq!(
            runner.layer_behavior_config(0),
            config_before,
            "{behavior} {key} config"
        );
        assert_eq!(
            runner.serialized_state_for_layer(0).unwrap()[key],
            base,
            "{behavior} {key} world"
        );
    }
}
