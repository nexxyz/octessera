//! Each behavior's settings as a fresh world has them: the rows a binding may name under
//! `layers.N.build.<behaviorId>.<field>`, and the values a patch leaves out of a behavior the
//! layer is not playing.

use platform_core::{BehaviorConfigItemType, NativeBehavior};
use serde_json::{Map, Value};
use std::collections::BTreeMap;
use std::sync::OnceLock;

struct BehaviorSettings {
    rows: Vec<(String, BehaviorConfigItemType)>,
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
        .filter(|item| item.item_type != BehaviorConfigItemType::Action)
        .map(|item| (item.key, item.item_type))
        .collect::<Vec<_>>();
    let world = state
        .and_then(|state| behavior.serialize(&state).ok())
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

/// The type of `behavior_id`'s settings row `field`; `None` when it has no such row.
pub(super) fn behavior_setting_kind(
    behavior_id: &str,
    field: &str,
) -> Option<BehaviorConfigItemType> {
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

/// `behavior_id`'s settings as a fresh world has them; an empty object for `none`.
pub(super) fn behavior_default_settings(behavior_id: &str) -> Value {
    behavior_settings(behavior_id)
        .map(|settings| settings.defaults.clone())
        .unwrap_or_else(|| Value::Object(Map::new()))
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
