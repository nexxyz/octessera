use super::*;
use crate::native_menu::PlatformAction;

#[test]
pub(crate) fn menu_binding_actions_update_param_xy_and_aux_targets() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    let binding = NativeParamBinding {
        key: "instruments.0.mixer.volume".into(),
        label: Some("Volume".into()),
        kind: "number".into(),
        min: Some(0),
        max: Some(100),
        step: Some(1),
        user_min: None,
        user_max: None,
        options: vec![],
        invert: false,
    };

    runner
        .execute_menu_action(NativeMenuAction::SetParamBinding {
            target: "param:0:x:0".into(),
            binding: binding.clone(),
        })
        .unwrap();
    runner
        .execute_menu_action(NativeMenuAction::SetParamBinding {
            target: "xy:x".into(),
            binding: binding.clone(),
        })
        .unwrap();
    runner
        .execute_menu_action(NativeMenuAction::SetParamBinding {
            target: "aux:0:turn".into(),
            binding,
        })
        .unwrap();

    assert_eq!(
        runner.layers[0].param_mods.slots(ModulationAxis::X)[0]
            .as_ref()
            .unwrap()
            .key,
        "instruments.0.mixer.volume"
    );
    assert_eq!(
        runner.xy.x_binding.as_ref().unwrap().key,
        "instruments.0.mixer.volume"
    );
    assert_eq!(
        runner.aux_bindings[0]
            .as_ref()
            .and_then(|binding| binding.turn_key.as_deref()),
        Some("instruments.0.mixer.volume")
    );

    runner
        .execute_menu_action(NativeMenuAction::SetClick {
            slot: crate::native_menu::ClickPickerSlot::Aux {
                index: 0,
                shifted: false,
            },
            action: Some(Box::new(NativeMenuAction::PlatformEffect(
                PlatformAction::SampleAssign {
                    instrument_slot: 0,
                    sample_slot: 0,
                },
            ))),
        })
        .unwrap();
    assert!(matches!(
        runner.aux_bindings[0]
            .as_ref()
            .and_then(|binding| binding.press_action.as_ref()),
        Some(NativeMenuAction::PlatformEffect(
            PlatformAction::SampleAssign {
                instrument_slot: 0,
                sample_slot: 0
            }
        ))
    ));
}

#[test]
pub(crate) fn representative_selector_actions_update_link_aux_and_play_xy_bindings() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    let binding = NativeParamBinding {
        key: "mixer.buses.0.slot1.delay.mixPct".into(),
        label: Some("Mix".into()),
        kind: "number".into(),
        min: Some(0),
        max: Some(100),
        step: Some(1),
        user_min: None,
        user_max: None,
        options: vec![],
        invert: false,
    };

    for target in ["param:0:x:0", "aux:1:turn", "xy:y"] {
        runner
            .execute_menu_action(NativeMenuAction::SetParamBinding {
                target: target.into(),
                binding: binding.clone(),
            })
            .unwrap();
    }

    assert_eq!(
        runner.layers[0].param_mods.slots(ModulationAxis::X)[0]
            .as_ref()
            .unwrap()
            .key,
        binding.key
    );
    assert_eq!(
        runner.aux_bindings[1]
            .as_ref()
            .and_then(|binding| binding.turn_key.as_deref()),
        Some(binding.key.as_str())
    );
    assert_eq!(runner.xy.y_binding.as_ref().unwrap().key, binding.key);
}

pub(crate) fn collect_set_binding_keys(
    item: &crate::native_menu::NativeMenuItem,
    target: &str,
    keys: &mut Vec<String>,
) {
    if let crate::native_menu::NativeMenuValue::Action(NativeMenuAction::SetParamBinding {
        target: action_target,
        binding,
    }) = &item.value
    {
        if action_target == target {
            keys.push(binding.key.clone());
        }
    }
    for child in &item.children {
        collect_set_binding_keys(child, target, keys);
    }
}

#[test]
pub(crate) fn generated_selector_trees_expose_representative_bindings() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.play_mode = PlayMode::Xy;
    runner.rebuild_menu();

    for (target, expected_key) in [
        ("param:0:x:0", "layers.0.link.triggerProbabilityHighPct"),
        ("aux:0:turn", "layers.0.link.triggerProbabilityHighPct"),
        ("xy:x", "layers.0.link.triggerProbabilityHighPct"),
    ] {
        let picker = runner.menu.item_for_key(target).expect("picker target");
        let mut keys = Vec::new();
        collect_set_binding_keys(&picker, target, &mut keys);
        assert!(
            keys.iter().any(|key| key == expected_key),
            "{target} should expose {expected_key}, got {keys:?}"
        );
    }

    let picker = runner
        .menu
        .item_for_key("param:0:x:0")
        .expect("sense x picker");
    let group_labels = picker
        .children
        .iter()
        .filter(|child| matches!(child.value, crate::native_menu::NativeMenuValue::Group))
        .map(|child| child.label.as_str())
        .collect::<Vec<_>>();
    assert_eq!(group_labels, vec!["Build", "Link", "Shape", "Play"]);
}

#[test]
pub(crate) fn behavior_target_picker_uses_per_layer_behavior_rows_and_hides_none_layers() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.layers[1].behavior_id = "life".into();
    runner.layers[1].name = "life".into();
    runner.layers[2].behavior_id = "none".into();
    runner.layers[2].name = "none".into();
    runner.rebuild_menu();

    let picker = runner
        .menu
        .item_for_key("param:0:x:0")
        .expect("sense x picker");
    let behavior_group = picker
        .children
        .iter()
        .find(|child| child.label == "Build")
        .expect("Build target group");

    assert!(behavior_group
        .children
        .iter()
        .any(|child| child.label == "L1: life"));
    assert!(!behavior_group
        .children
        .iter()
        .any(|child| child.label.contains("none")));
}
