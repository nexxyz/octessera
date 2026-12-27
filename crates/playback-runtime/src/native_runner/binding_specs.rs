use super::binding_payload::param_binding_payload;
use super::*;

pub(super) fn param_mods_payload(param_mods: &NativeParamMods) -> Value {
    let slots = |slots: &[Option<NativeParamBinding>]| {
        json!([
            param_binding_payload(slots.first().and_then(Option::as_ref)),
            param_binding_payload(slots.get(1).and_then(Option::as_ref))
        ])
    };
    json!({
        "x": slots(&param_mods.x),
        "y": slots(&param_mods.y),
        "intensity": slots(&param_mods.intensity)
    })
}

pub(super) fn param_mod_configs(layers: &[NativeLayer]) -> Vec<NativeParamModsConfig> {
    layers
        .iter()
        .map(|layer| &layer.param_mods)
        .map(|mods| {
            let specs = |slots: &[Option<NativeParamBinding>]| {
                [0, 1].map(|slot| {
                    slots
                        .get(slot)
                        .and_then(Option::as_ref)
                        .map(param_binding_spec_from_native)
                })
            };
            NativeParamModsConfig {
                x: specs(&mods.x),
                y: specs(&mods.y),
                intensity: specs(&mods.intensity),
            }
        })
        .collect()
}

pub(super) fn aux_binding_configs(
    bindings: &[Option<NativeAuxBinding>],
) -> Vec<NativeAuxBindingConfig> {
    bindings
        .iter()
        .map(|binding| NativeAuxBindingConfig {
            turn: binding
                .as_ref()
                .and_then(|binding| binding.turn_key.as_deref())
                .map(aux_turn_binding_spec),
            click: binding
                .as_ref()
                .and_then(|binding| binding.press_action.clone()),
        })
        .collect()
}

pub(super) fn aux_bindings_payload(bindings: &[Option<NativeAuxBinding>]) -> Value {
    let mut object = serde_json::Map::new();
    for (index, binding) in bindings.iter().enumerate() {
        let key = format!("aux{}", index + 1);
        let value = if let Some(binding) = binding {
            json!({
                "turnKey": binding.turn_key.clone(),
                "pressAction": press_action_payload(binding.press_action.as_ref()),
            })
        } else {
            Value::Null
        };
        object.insert(key, value);
    }
    Value::Object(object)
}

/// A bound click action as saved: an Aux click or a Faders action tile.
pub(super) fn press_action_payload(action: Option<&NativeMenuAction>) -> Value {
    debug_assert!(
        !matches!(action, Some(NativeMenuAction::RestartActiveLayer)),
        "a bound Restart Layer takes its layer when it is bound"
    );
    match action {
        Some(NativeMenuAction::LayerBehaviorAction {
            layer_index,
            action_type,
        }) => {
            json!({ "kind": "behavior_action", "actionType": action_type, "layer": layer_index })
        }
        Some(NativeMenuAction::PlatformEffect(action)) => {
            json!({ "kind": "platform_effect", "action": action.as_wire() })
        }
        Some(NativeMenuAction::CloneInstrument { index }) => {
            json!({ "kind": "instrument_clone", "slot": index })
        }
        Some(NativeMenuAction::ResetInstrument { index }) => {
            json!({ "kind": "instrument_reset", "slot": index })
        }
        Some(NativeMenuAction::RestartLayer { layer_index }) => {
            json!({ "kind": "restart_layer", "layer": layer_index })
        }
        None
        | Some(
            NativeMenuAction::BehaviorAction(_)
            | NativeMenuAction::RestartActiveLayer
            | NativeMenuAction::SelectBehavior(_)
            | NativeMenuAction::SelectLayerBehavior { .. }
            | NativeMenuAction::SelectNoteSet { .. }
            | NativeMenuAction::NavigateBack
            | NativeMenuAction::SetParamBinding { .. }
            | NativeMenuAction::ClearParamBinding { .. }
            | NativeMenuAction::SetAuxClick { .. }
            | NativeMenuAction::SetShiftAuxClick { .. }
            | NativeMenuAction::SetFaderTileAction { .. }
            | NativeMenuAction::TypeDefaults(_),
        ) => Value::Null,
    }
}

pub(super) fn aux_turn_binding_spec(key: &str) -> NativeParamBindingSpec {
    NativeParamBindingSpec {
        key: key.into(),
        label: None,
        kind: "number".into(),
        min: None,
        max: None,
        step: None,
        user_min: None,
        user_max: None,
        options: vec![],
        invert: false,
    }
}

pub(super) fn param_binding_spec_from_native(
    binding: &NativeParamBinding,
) -> NativeParamBindingSpec {
    NativeParamBindingSpec {
        key: binding.key.clone(),
        label: binding.label.clone(),
        kind: binding.kind.clone(),
        min: binding.min.map(|value| value as i32),
        max: binding.max.map(|value| value as i32),
        step: binding.step.map(|value| value as i32),
        user_min: binding.user_min.map(|value| value as i32),
        user_max: binding.user_max.map(|value| value as i32),
        options: binding.options.clone(),
        invert: binding.invert,
    }
}

pub(super) fn native_binding_from_spec(binding: NativeParamBindingSpec) -> NativeParamBinding {
    let mut binding = NativeParamBinding {
        key: binding.key,
        label: binding.label,
        kind: binding.kind,
        min: binding.min.map(f64::from),
        max: binding.max.map(f64::from),
        step: binding.step.map(f64::from),
        user_min: binding.user_min.map(f64::from),
        user_max: binding.user_max.map(f64::from),
        options: binding.options,
        invert: binding.invert,
    };
    sanitize_binding_user_range(&mut binding);
    binding
}
