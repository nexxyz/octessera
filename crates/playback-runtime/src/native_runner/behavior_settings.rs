//! Each behavior's settings as a fresh world has them: the rows a binding may name under
//! `layers.N.build.<behaviorId>.<field>`, and the values a patch leaves out of a behavior the
//! layer is not playing.

use super::modulation::target::TargetValueKind;
use platform_core::{BehaviorConfigItem, BehaviorConfigItemType, NativeBehavior};
use serde_json::{Map, Value};
use std::collections::BTreeMap;
use std::sync::OnceLock;

struct BehaviorSettings {
    rows: Vec<(String, TargetValueKind)>,
    defaults: Value,
}

fn behavior_settings(behavior_id: &str) -> Option<&'static BehaviorSettings> {
    static ALL: OnceLock<BTreeMap<&'static str, BehaviorSettings>> = OnceLock::new();
    ALL.get_or_init(|| {
        NativeBehavior::ALL
            .into_iter()
            .filter(|behavior| *behavior != NativeBehavior::None)
            .map(|behavior| (behavior.id(), fresh_settings(behavior)))
            .collect()
    })
    .get(behavior_id)
}

fn fresh_settings(behavior: NativeBehavior) -> BehaviorSettings {
    let state = behavior.init(Value::Null).ok();
    let rows = state
        .as_ref()
        .and_then(|state| behavior.config_menu(state).ok().flatten())
        .unwrap_or_default()
        .into_iter()
        .filter_map(|item| {
            let kind = value_kind(&item)?;
            Some((item.key, kind))
        })
        .collect::<Vec<_>>();
    let world = state
        .and_then(|state| state.full_state().ok())
        .unwrap_or(Value::Null);
    let defaults = rows
        .iter()
        .map(|(key, _)| key.as_str())
        .chain(behavior.action_setting_keys().iter().copied())
        .filter_map(|key| {
            Some((
                key.to_string(),
                platform_core::world_setting(&world, key)?.clone(),
            ))
        })
        .collect::<Map<_, _>>();
    BehaviorSettings {
        rows,
        defaults: Value::Object(defaults),
    }
}

/// The kind of value a settings row holds; `None` for an action, which holds none.
fn value_kind(item: &BehaviorConfigItem) -> Option<TargetValueKind> {
    match item.item_type {
        BehaviorConfigItemType::Number if item.names_one => Some(TargetValueKind::Named),
        BehaviorConfigItemType::Number => Some(TargetValueKind::Numeric),
        BehaviorConfigItemType::Enum => Some(TargetValueKind::Enum),
        BehaviorConfigItemType::Bool => Some(TargetValueKind::Bool),
        BehaviorConfigItemType::Action => None,
    }
}

/// The value kind of `behavior_id`'s settings row `field`; `None` when it has no such row.
pub(super) fn behavior_setting_kind(behavior_id: &str, field: &str) -> Option<TargetValueKind> {
    behavior_settings(behavior_id)?
        .rows
        .iter()
        .find(|(key, _)| key == field)
        .map(|(_, kind)| *kind)
}

/// Whether a layer's Build key `key` names a behavior, whose settings block it then holds.
pub(super) fn is_behavior_block(key: &str) -> bool {
    key != "none" && platform_core::get_native_behavior(key).is_some()
}

/// `behavior_id`'s settings as a fresh world has them; `Null` for `none`, which has none, and an
/// empty object for an unknown behavior.
pub(super) fn behavior_default_settings(behavior_id: &str) -> Value {
    if behavior_id == "none" {
        return Value::Null;
    }
    behavior_settings(behavior_id)
        .map(|settings| settings.defaults.clone())
        .unwrap_or_else(|| Value::Object(Map::new()))
}

/// The settings block a patch saves for the behavior a layer plays: every setting as `config`
/// holds it, else as `world` has it, else at its default. `world` is the world's full state or
/// its save, which leaves out only settings at their defaults.
pub(super) fn full_behavior_block(
    behavior_id: &str,
    config: &Value,
    world: Option<&Value>,
) -> Value {
    let mut block = behavior_default_settings(behavior_id);
    let Value::Object(fields) = &mut block else {
        return block;
    };
    for (field, value) in fields.iter_mut() {
        if let Some(setting) = world.and_then(|world| platform_core::world_setting(world, field)) {
            *value = setting.clone();
        }
    }
    if let Value::Object(config) = config {
        fields.extend(
            config
                .iter()
                .map(|(field, value)| (field.clone(), value.clone())),
        );
    }
    block
}

impl super::NativeRunner {
    /// The key of layer `layer_index`'s setting `field` under the behavior it plays.
    pub(super) fn behavior_setting_key(&self, layer_index: usize, field: &str) -> String {
        let behavior_id = self
            .layers
            .get(layer_index)
            .map_or("none", |layer| layer.behavior_id.as_str());
        format!("layers.{layer_index}.build.{behavior_id}.{field}")
    }

    /// What layer `layer_index`'s Defaults row changes: each setting whose value in the world
    /// differs from its behavior's default, at that default, and whether the world takes them all
    /// without starting over.
    pub(super) fn behavior_defaults_change(
        &self,
        layer_index: usize,
    ) -> (Vec<(String, Value)>, bool) {
        let Some(layer) = self.layers.get(layer_index) else {
            return (Vec::new(), true);
        };
        let state = layer.engine.state();
        let world = state.full_state().unwrap_or(Value::Null);
        let changes = behavior_default_settings(&layer.behavior_id)
            .as_object()
            .into_iter()
            .flatten()
            .filter(|(field, default)| {
                platform_core::world_setting(&world, field) != Some(*default)
            })
            .map(|(field, default)| (field.clone(), default.clone()))
            .collect::<Vec<_>>();
        let in_place = changes
            .iter()
            .all(|(field, value)| state.takes_setting_in_place(field, value));
        (changes, in_place)
    }

    /// Layer and field of a setting key of the behavior its layer plays now; `None` for any
    /// other key, a key of a behavior the layer does not play among them.
    pub(super) fn active_behavior_setting<'key>(
        &self,
        key: &'key str,
    ) -> Option<(usize, &'key str)> {
        let (index, behavior_id, field) = super::parse_behavior_setting_key(key)?;
        (self.layers.get(index)?.behavior_id == behavior_id).then_some((index, field))
    }
}
