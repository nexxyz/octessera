use super::binding_payload::param_binding_payload;
use super::*;

pub(super) fn param_mods_payload(param_mods: &NativeParamMods) -> Value {
    let by_source = ModulationAxis::ALL.map(|source| {
        let slots = param_mods.slots(source).each_ref();
        let payload = slots.map(|slot| param_binding_payload(slot.as_ref()));
        (source.wire_name().into(), json!(payload))
    });
    Value::Object(by_source.into_iter().collect())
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
            | NativeMenuAction::SetClick { .. }
            | NativeMenuAction::TypeDefaults(_),
        ) => Value::Null,
    }
}

pub(super) fn aux_turn_binding_spec(key: &str) -> NativeParamBinding {
    NativeParamBinding {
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
