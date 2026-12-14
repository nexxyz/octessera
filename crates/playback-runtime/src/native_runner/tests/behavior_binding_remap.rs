use super::*;

const LIFE_KEY: &str = "layers.0.build.behaviorConfig.randomTickInterval";
const OTHER_KEY: &str = "layers.1.build.behaviorConfig.randomTickInterval";

fn life_runner() -> NativeRunner {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.select_layer_behavior(0, "life").unwrap();
    runner.select_layer_behavior(1, "life").unwrap();
    runner
}

fn bound_key(binding: &Option<NativeParamBinding>) -> Option<&str> {
    binding.as_ref().map(|binding| binding.key.as_str())
}

fn aux_turn(key: &str) -> Option<NativeAuxBinding> {
    Some(NativeAuxBinding {
        turn_key: Some(key.into()),
        press_action: None,
    })
}

#[test]
fn changing_one_layers_behavior_remaps_only_the_bindings_that_target_it() {
    let mut runner = life_runner();
    let binding = |key| Some(number_binding(key, "Interval", 1.0, 20.0, 1.0));
    runner.aux_bindings[0] = aux_turn(LIFE_KEY);
    runner.aux_bindings[1] = aux_turn(OTHER_KEY);
    runner.shift_aux_bindings[0] = aux_turn(LIFE_KEY);
    runner.midi_cc_mappings[0].target = binding(LIFE_KEY);
    runner.midi_cc_mappings[1].target = binding(OTHER_KEY);
    runner.faders.sliders[0][1] = binding(LIFE_KEY);
    runner.xy.x_binding = binding(LIFE_KEY);
    runner.layers[2].param_mods.x[0] = binding(LIFE_KEY);
    runner.layers[2].param_mods.y[0] = binding(OTHER_KEY);

    runner.select_layer_behavior(0, "brain").unwrap();

    let brain = "layers.0.build.behaviorConfig.seedInterval";
    let turn =
        |binding: &Option<NativeAuxBinding>| binding.as_ref().and_then(|aux| aux.turn_key.clone());
    assert_eq!(turn(&runner.aux_bindings[0]).as_deref(), Some(brain));
    assert_eq!(turn(&runner.shift_aux_bindings[0]).as_deref(), Some(brain));
    assert_eq!(turn(&runner.aux_bindings[1]).as_deref(), Some(OTHER_KEY));
    assert_eq!(bound_key(&runner.midi_cc_mappings[0].target), Some(brain));
    assert_eq!(
        bound_key(&runner.midi_cc_mappings[1].target),
        Some(OTHER_KEY)
    );
    assert_eq!(bound_key(&runner.faders.sliders[0][1]), Some(brain));
    assert_eq!(bound_key(&runner.xy.x_binding), Some(brain));
    assert_eq!(bound_key(&runner.layers[2].param_mods.x[0]), Some(brain));
    assert_eq!(
        bound_key(&runner.layers[2].param_mods.y[0]),
        Some(OTHER_KEY)
    );
}

#[test]
fn a_binding_left_on_a_row_the_behavior_lacks_skips_that_row_and_keeps_the_rest() {
    let mut runner = life_runner();
    select_behavior(&mut runner, "twinkle");
    let deltas = [
        ("gliderSpawnInterval".to_string(), json!(5)),
        ("clusterBiasPct".to_string(), json!(73)),
    ];

    let changed = runner
        .apply_layer_behavior_config_deltas_from_modulation(0, &deltas)
        .unwrap();

    assert!(changed);
    assert_eq!(runner.layers[0].behavior_config["clusterBiasPct"], 73);
}
