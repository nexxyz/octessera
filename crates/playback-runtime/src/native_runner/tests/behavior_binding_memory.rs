use super::*;

const LIFE_KEY: &str = "layers.0.build.life.randomTickInterval";
const OTHER_KEY: &str = "layers.1.build.life.randomTickInterval";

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
fn a_behavior_switch_keeps_every_binding_and_its_own_come_back_with_the_behavior() {
    let mut runner = life_runner();
    let binding = |key| Some(number_binding(key, "Interval", 1, 20, 1));
    runner.aux_bindings[0] = aux_turn(LIFE_KEY);
    runner.aux_bindings[1] = aux_turn(OTHER_KEY);
    runner.shift_aux_bindings[0] = aux_turn(LIFE_KEY);
    runner.midi_cc_mappings[0].target = binding(LIFE_KEY);
    runner.faders.sliders[0][1] = binding(LIFE_KEY);
    runner.xy.x_binding = binding(LIFE_KEY);
    runner.layers[2].param_mods.slots_mut(ModulationAxis::X)[0] = binding(LIFE_KEY);
    runner.display.toast = None;

    select_behavior(&mut runner, "brain");
    assert_eq!(
        runner
            .display
            .toast
            .as_ref()
            .map(|toast| toast.message.as_str()),
        Some("6 bindings not active")
    );
    let turn =
        |binding: &Option<NativeAuxBinding>| binding.as_ref().and_then(|aux| aux.turn_key.clone());
    assert_eq!(turn(&runner.aux_bindings[0]).as_deref(), Some(LIFE_KEY));
    assert_eq!(turn(&runner.aux_bindings[1]).as_deref(), Some(OTHER_KEY));
    assert_eq!(
        bound_key(&runner.midi_cc_mappings[0].target),
        Some(LIFE_KEY)
    );
    assert_eq!(bound_key(&runner.xy.x_binding), Some(LIFE_KEY));
    let mut deltas = BTreeMap::new();
    assert!(!runner.apply_param_binding_value(LIFE_KEY, json!(9), &mut deltas));
    assert!(
        deltas.is_empty(),
        "a key of the behavior the layer left writes nothing"
    );

    device_input(
        &mut runner,
        json!({ "type": "encoder_turn", "id": "aux1", "delta": 1 }),
    );
    assert_eq!(
        runner
            .display
            .toast
            .as_ref()
            .map(|toast| toast.message.as_str()),
        Some("L1 Interval not active")
    );

    select_behavior(&mut runner, "life");
    assert!(runner.apply_param_binding_value(LIFE_KEY, json!(9), &mut deltas));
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
