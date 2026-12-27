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

/// A Boids or Orbit world saved before it held its count row keeps only `activeCount`; a patch
/// whose block leaves the row out loads at that count instead of growing to the default.
#[test]
fn a_world_saved_without_its_count_row_loads_at_its_saved_count() {
    for (behavior, key, count) in [("boids", "flockSize", 5), ("orbit", "particleCount", 3)] {
        let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
        select_behavior(&mut runner, behavior);
        runner
            .apply_layer_behavior_config_deltas(0, &[(key.into(), json!(count))])
            .unwrap();
        runner.layers[0].engine.tick().unwrap();
        let mut patch = runner.patch_payload().unwrap();
        let build = &mut patch["runtimeConfig"]["layers"][0]["build"];
        build[behavior].as_object_mut().unwrap().remove(key);
        build["savedState"].as_object_mut().unwrap().remove(key);
        assert_eq!(build["savedState"]["activeCount"], count);

        let mut loaded = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
        loaded.apply_patch_payload_preserving_device(patch).unwrap();
        loaded.layers[0].engine.tick().unwrap();
        loaded.rebuild_menu();
        let key = loaded.behavior_setting_key(0, key);
        assert_eq!(
            loaded.menu.number_for_key(&key),
            Some(count),
            "{behavior} row"
        );
        assert_eq!(
            loaded.serialized_state_for_layer(0).unwrap()["activeCount"],
            count,
            "{behavior} world"
        );
    }
}
