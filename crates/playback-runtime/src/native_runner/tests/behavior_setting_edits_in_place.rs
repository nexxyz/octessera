use super::audio_restart_persistence::{enter_edit, press, turn};
use super::*;

fn factory_runner() -> NativeRunner {
    let documents = split_system_patch_documents(&crate::pi_default_config()).unwrap();
    super::system_boot_load::booted_runner(
        super::system_boot_load::board_config(),
        documents.system,
        documents.patch,
    )
}

/// The layer's running world without the one setting the edit changes.
fn world_without(runner: &NativeRunner, layer: usize, setting: &str) -> Value {
    let mut state = runner.layers[layer].engine.serialized_state().unwrap();
    state.as_object_mut().unwrap().remove(setting);
    state
}

#[test]
fn a_knob_turn_on_a_life_setting_keeps_the_drawn_grid() {
    let mut runner = factory_runner();
    assert_eq!(runner.layers[0].behavior_id, "life");
    let empty = runner.layers[0].engine.state().clone();
    for (x, y) in [(2, 3), (3, 3), (4, 3)] {
        device_input(&mut runner, json!({ "type": "grid_press", "x": x, "y": y }));
        device_input(
            &mut runner,
            json!({ "type": "grid_release", "x": x, "y": y }),
        );
    }
    assert_ne!(runner.layers[0].engine.state(), &empty);
    let drawn = world_without(&runner, 0, "randomTickInterval");
    runner.layer_behavior_rebuilds = 0;

    let key = "layers.0.build.behaviorConfig.randomTickInterval";
    let before = runner.menu.number_for_key(key).unwrap();
    enter_edit(&mut runner, key);
    turn(&mut runner, 1);
    press(&mut runner);

    assert_eq!(runner.menu.number_for_key(key), Some(before + 1));
    assert_eq!(
        runner.layers[0].behavior_config["randomTickInterval"],
        before + 1
    );
    assert_eq!(runner.layer_behavior_rebuilds, 0);
    assert_eq!(world_without(&runner, 0, "randomTickInterval"), drawn);
}

#[test]
fn the_factory_aux_3_on_twinkle_density_keeps_the_sky() {
    let mut runner = factory_runner();
    assert_eq!(runner.layers[4].behavior_id, "twinkle");
    for pressed in [true, false] {
        device_input(
            &mut runner,
            json!({ "type": "button_s", "pressed": pressed }),
        );
    }
    internal_pulses(&mut runner, 96);
    let sky = world_without(&runner, 4, "density");
    let density = runner.layers[4].engine.serialized_state().unwrap()["density"]
        .as_i64()
        .unwrap();
    runner.layer_behavior_rebuilds = 0;

    device_input(
        &mut runner,
        json!({ "type": "encoder_turn", "id": "aux3", "delta": 1 }),
    );

    assert_eq!(runner.layers[4].behavior_config["density"], density + 1);
    assert_eq!(
        runner.layers[4].engine.serialized_state().unwrap()["density"],
        density + 1
    );
    assert_eq!(runner.layer_behavior_rebuilds, 0);
    assert_eq!(world_without(&runner, 4, "density"), sky);
}

#[test]
fn a_pattern_turn_starts_twinkle_over_on_the_new_layout_at_once() {
    let mut runner = factory_runner();
    let sky = runner.layers[4].engine.state().clone();
    runner.layer_behavior_rebuilds = 0;

    let key = "layers.4.build.behaviorConfig.pattern";
    let before = runner.menu.number_for_key(key).unwrap();
    enter_edit(&mut runner, key);
    turn(&mut runner, 1);
    press(&mut runner);

    assert_ne!(runner.layers[4].behavior_config["pattern"], before);
    assert_eq!(runner.layer_behavior_rebuilds, 1);
    assert_ne!(runner.layers[4].engine.state(), &sky);
}
