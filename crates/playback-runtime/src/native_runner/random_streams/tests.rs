use super::super::*;
use super::DEFAULT_RANDOM_SEED;
use crate::protocol::SyncSource;

fn runner_with(payload: Value) -> NativeRunner {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    let payload = crate::native_runner::tests::config_with(&runner, payload);
    runner.apply_config_payload(payload).unwrap();
    runner
}

fn forest_fire_patch(seed: u16, seeded: bool) -> Value {
    json!({ "runtimeConfig": {
        "randomSeed": seed,
        "activeLayerIndex": 0,
        "layers": [{ "build": { "behaviorId": "forest_fire", "seeded": seeded } }]
    } })
}

fn press(runner: &mut NativeRunner, input: Value) {
    runner
        .send(HostMessage::DeviceInput {
            input,
            request_snapshot: None,
        })
        .unwrap();
}

fn play_from_stop(runner: &mut NativeRunner, steps: usize) -> Vec<Vec<bool>> {
    press(runner, json!({ "type": "button_s", "pressed": true }));
    (0..steps)
        .map(|_| {
            runner
                .send(HostMessage::TransportPulseStep {
                    pulses: 24,
                    source: SyncSource::Internal,
                    at_ppqn_pulse: None,
                    request_snapshot: None,
                })
                .unwrap();
            runner.active_engine().model().unwrap().tiles
        })
        .collect()
}

#[test]
fn seeded_layers_replay_the_same_world_from_the_same_patch() {
    let mut first = runner_with(forest_fire_patch(7, true));
    let mut second = runner_with(forest_fire_patch(7, true));
    let mut reseeded = runner_with(forest_fire_patch(8, true));

    let played = play_from_stop(&mut first, 16);
    assert_eq!(play_from_stop(&mut second, 16), played);
    assert_ne!(play_from_stop(&mut reseeded, 16), played);
}

#[test]
fn seed_settings_round_trip_and_old_patches_stay_unseeded() {
    let runner = runner_with(json!({ "runtimeConfig": {
        "randomSeed": 42,
        "layers": [{ "build": { "seeded": true }, "link": { "seeded": true } }]
    } }));
    let payload = runner.config_payload();
    assert_eq!(payload["runtimeConfig"]["randomSeed"], 42);
    assert_eq!(
        payload["runtimeConfig"]["layers"][0]["build"]["seeded"],
        true
    );
    assert_eq!(
        payload["runtimeConfig"]["layers"][0]["link"]["seeded"],
        true
    );
    assert_eq!(
        payload["runtimeConfig"]["layers"][1]["build"]["seeded"],
        false
    );

    let old = runner_with(json!({ "runtimeConfig": { "layers": [{}] } }));
    assert_eq!(old.random_seed, DEFAULT_RANDOM_SEED);
    assert!(old.layers.iter().all(|layer| !layer.seeded));
    assert!(old
        .layers
        .iter()
        .map(|layer| &layer.link)
        .all(|layer| !layer.seeded));
}

#[test]
fn out_of_range_seeds_fail_document_validation() {
    for seed in [0, 10_000] {
        let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
        let mut document = runner.config_payload();
        document["runtimeConfig"]["randomSeed"] = json!(seed);
        assert!(runner.apply_config_payload(document).is_err());
        assert_eq!(runner.random_seed, DEFAULT_RANDOM_SEED);
    }
}

#[test]
fn menu_edits_drive_the_seed_and_both_seeded_switches() {
    let mut runner = runner_with(forest_fire_patch(1, false));

    runner.menu.turn_key("randomSeed", 4);
    assert!(runner.apply_menu_key_fast("randomSeed"));
    assert_eq!(runner.random_seed, 5);

    let unseeded = runner.layer_random_seed(0);
    runner.menu.turn_key("layers.0.build.seeded", 1);
    assert!(runner.apply_menu_key_fast("layers.0.build.seeded"));
    assert!(runner.layers[0].seeded);
    assert_ne!(runner.layer_random_seed(0), unseeded);

    runner.menu.turn_key("layers.0.link.seeded", 1);
    assert!(runner.apply_menu_key_fast("layers.0.link.seeded"));
    assert!(runner.layers[0].link.seeded);
}

#[test]
fn seeded_link_streams_restart_and_each_unseeded_layer_keeps_its_own_stream() {
    let mut runner = runner_with(json!({ "runtimeConfig": {
        "randomSeed": 3,
        "layers": [{ "link": { "seeded": true } }, { "link": { "seeded": false } }]
    } }));
    let start = runner.probability_rng(0);
    let other = runner.probability_rng(2);
    runner.store_probability_rng(0, 99);
    runner.store_probability_rng(1, 77);
    assert_eq!(runner.probability_rng(0), 99);
    assert_eq!(runner.probability_rng(1), 77);
    assert_eq!(runner.probability_rng(2), other);

    press(&mut runner, json!({ "type": "button_s", "pressed": true }));
    assert_eq!(runner.probability_rng(0), start);
}

#[test]
fn loading_a_patch_without_seed_fields_does_not_inherit_seeding() {
    let mut runner = runner_with(json!({ "runtimeConfig": {
        "randomSeed": 42,
        "layers": [{ "build": { "seeded": true }, "link": { "seeded": true } }]
    } }));
    let mut old_patch = runner
        .capture_config_snapshot()
        .into_portable_patch_payload()
        .unwrap();
    let runtime = old_patch["runtimeConfig"].as_object_mut().unwrap();
    runtime.remove("randomSeed");
    for layer in runtime["layers"].as_array_mut().unwrap() {
        layer["build"].as_object_mut().unwrap().remove("seeded");
        layer["link"].as_object_mut().unwrap().remove("seeded");
    }

    runner
        .apply_patch_payload_preserving_device(old_patch)
        .unwrap();

    assert_eq!(runner.random_seed, DEFAULT_RANDOM_SEED);
    assert!(runner.layers.iter().all(|layer| !layer.seeded));
    assert!(runner
        .layers
        .iter()
        .map(|layer| &layer.link)
        .all(|layer| !layer.seeded));
}

#[test]
fn unseeded_layers_draw_the_same_whichever_layer_is_selected() {
    let worlds = |active: usize| {
        let mut runner = runner_with(json!({ "runtimeConfig": {
            "activeLayerIndex": active,
            "layers": [
                { "build": { "behaviorId": "forest_fire" } },
                { "build": { "behaviorId": "forest_fire" } }
            ]
        } }));
        play_from_stop(&mut runner, 16);
        [0, 1].map(|layer| runner.layers[layer].engine.model().unwrap().tiles)
    };
    let first_selected = worlds(0);
    assert_ne!(first_selected[0], first_selected[1]);
    assert_eq!(worlds(1), first_selected);
}

#[test]
fn resetting_an_unseeded_layer_from_the_menu_grows_a_new_world_each_time() {
    let mut runner = runner_with(forest_fire_patch(1, false));
    let mut worlds = Vec::new();
    for _ in 0..3 {
        assert!(runner.menu.focus_item_key("behavior.restart"));
        press(
            &mut runner,
            json!({ "type": "encoder_press", "id": "main" }),
        );
        worlds.push(runner.active_engine().model().unwrap().tiles);
    }
    assert_ne!(worlds[0], worlds[1]);
    assert_ne!(worlds[1], worlds[2]);
}
