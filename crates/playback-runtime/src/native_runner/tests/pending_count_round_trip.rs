use super::*;

/// A count raised since the last step survives a save and a reload: the world loads at the saved
/// count and its next step grows it the live way, so the new members start from a member's tile.
#[test]
fn a_count_set_before_the_next_step_survives_a_save_and_reload() {
    for (behavior, key, old, new, count_key, members) in [
        (
            "lava_lamp",
            "blobCount",
            4,
            7,
            "activeCount",
            Some(("x", "y")),
        ),
        (
            "physarum",
            "agentCount",
            20,
            30,
            "activeCount",
            Some(("x", "y")),
        ),
        (
            "boids",
            "flockSize",
            12,
            20,
            "activeCount",
            Some(("x", "y")),
        ),
        (
            "orbit",
            "particleCount",
            8,
            14,
            "activeCount",
            Some(("x", "y")),
        ),
        ("pong", "paddleSize", 3, 4, "paddleSize", None),
    ] {
        let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
        select_behavior(&mut runner, behavior);
        runner
            .apply_layer_behavior_config_deltas(0, &[(key.into(), json!(old))])
            .unwrap();
        runner
            .execute_menu_action(NativeMenuAction::RestartActiveLayer)
            .unwrap();
        runner.layers[0].engine.tick().unwrap();
        runner
            .apply_layer_behavior_config_deltas(0, &[(key.into(), json!(new))])
            .unwrap();
        let saved = runner.serialized_state_for_layer(0).unwrap();
        let before = saved[count_key].as_u64().unwrap();

        let patch = runner.patch_payload().unwrap();
        let build: crate::native_runner::BuildDto =
            serde_json::from_value(patch["runtimeConfig"]["layers"][0]["build"].clone()).unwrap();
        runner
            .replace_layer_engine_from_payload(0, behavior, &build)
            .unwrap();
        let loaded = runner.serialized_state_for_layer(0).unwrap();
        if members.is_some() {
            assert_eq!(
                loaded[count_key], before,
                "{behavior} loads at the saved count"
            );
        }
        runner.layers[0].engine.tick().unwrap();

        let stepped = runner.serialized_state_for_layer(0).unwrap();
        assert_eq!(stepped[count_key], new, "{behavior} grows on its next step");
        if let Some((x, y)) = members {
            let (xs, ys) = (
                stepped[x].as_array().unwrap(),
                stepped[y].as_array().unwrap(),
            );
            for i in old..new {
                assert!(
                    (xs[i].as_i64().unwrap(), ys[i].as_i64().unwrap()) != (0, 0),
                    "{behavior} member {i} starts from a member's tile"
                );
            }
        }
    }
}
