use super::*;

impl NativeRunner {
    pub(super) fn behavior_target_items(&self) -> Vec<Vec<crate::native_menu::NativeMenuItem>> {
        (0..self.layers.len())
            .map(|index| self.behavior_target_items_for_layer(index))
            .collect()
    }

    pub(super) fn generated_behavior_target_item(
        &self,
        key: &str,
    ) -> Option<crate::native_menu::NativeMenuItem> {
        let layer_index = parse_generated_behavior_target_layer_index(key)?;
        if self
            .layers
            .get(layer_index)
            .map(|layer| layer.behavior_id.as_str())
            == Some("none")
        {
            return None;
        }
        self.menu
            .item_for_key(key)
            .map(|item| self.synchronize_resident_behavior_target(layer_index, key, item))
            .or_else(|| self.behavior_target_item_for_layer(layer_index, key))
    }

    fn synchronize_resident_behavior_target(
        &self,
        layer_index: usize,
        key: &str,
        mut item: crate::native_menu::NativeMenuItem,
    ) -> crate::native_menu::NativeMenuItem {
        if !key.ends_with(".algorithmStep")
            || (self.menu.state.editing && self.menu.current_key() == Some(key))
        {
            return item;
        }
        let pulses = self.layer_step_rate_pulses(layer_index);
        if let crate::native_menu::NativeMenuValue::Enum { options, selected } = &mut item.value {
            if let Some(next) = options
                .iter()
                .position(|unit| crate::timing_units::note_unit_to_pulses(unit) == pulses)
            {
                *selected = next;
            }
        }
        item
    }

    pub(super) fn behavior_target_item_for_layer(
        &self,
        layer_index: usize,
        key: &str,
    ) -> Option<crate::native_menu::NativeMenuItem> {
        let behavior_id = self.layers.get(layer_index)?.behavior_id.as_str();
        if behavior_id == "none" {
            return None;
        }
        if key.ends_with(".algorithmStep") {
            return Some(step_rate_menu_item(
                key.into(),
                self.layer_step_rate_pulses(layer_index),
            ));
        }
        let behavior = platform_core::get_native_behavior(behavior_id)?;
        let (_, field) = self
            .active_behavior_setting(key)
            .filter(|(layer, _)| *layer == layer_index)?;
        let mut state = self.behavior_state_for_layer(layer_index);
        let items = match behavior.config_menu(&state) {
            Ok(items) => items,
            Err(_) => {
                state = self.default_behavior_state_for_layer(layer_index, behavior);
                behavior.config_menu(&state).ok()?
            }
        };
        let item = items?.into_iter().find(|item| item.key == field)?;
        let config = self
            .layers
            .get(layer_index)
            .map(|layer| &layer.behavior_config)
            .unwrap_or(&Value::Null);
        behavior_target_menu_item(layer_index, behavior, config, &state, item)
    }

    pub(super) fn behavior_target_items_for_layer(
        &self,
        layer_index: usize,
    ) -> Vec<crate::native_menu::NativeMenuItem> {
        let behavior_id = self
            .layers
            .get(layer_index)
            .map(|layer| layer.behavior_id.as_str())
            .unwrap_or("none");
        if behavior_id == "none" {
            return vec![];
        }
        let mut items = vec![step_rate_menu_item(
            format!("layers.{layer_index}.algorithmStep"),
            self.layer_step_rate_pulses(layer_index),
        )];
        let Some(behavior) = platform_core::get_native_behavior(behavior_id) else {
            return items;
        };
        let mut state = self.behavior_state_for_layer(layer_index);
        if behavior.config_menu(&state).is_err() {
            state = self.default_behavior_state_for_layer(layer_index, behavior);
        }
        let config = self
            .layers
            .get(layer_index)
            .map(|layer| &layer.behavior_config)
            .unwrap_or(&Value::Null);
        if let Ok(Some(config_items)) = behavior.config_menu(&state) {
            for item in config_items {
                if let Some(menu_item) =
                    behavior_target_menu_item(layer_index, behavior, config, &state, item)
                {
                    items.push(menu_item);
                }
            }
        }
        items
    }

    fn behavior_state_for_layer(&self, layer_index: usize) -> platform_core::NativeBehaviorState {
        self.layers
            .get(layer_index)
            .map(|layer| layer.engine.state().clone())
            .unwrap_or_else(|| self.engine_state())
    }

    fn default_behavior_state_for_layer(
        &self,
        layer_index: usize,
        behavior: platform_core::NativeBehavior,
    ) -> platform_core::NativeBehaviorState {
        let behavior_config = self
            .layers
            .get(layer_index)
            .map(|layer| layer.behavior_config.clone())
            .unwrap_or(Value::Null);
        platform_core::NativeLayerEngine::new(platform_core::NativeLayerEngineConfig {
            behavior,
            behavior_config,
            interpretation_profile: self.interpretation_profile_for_layer(layer_index),
            mapping_config: self.mapping_config_for_layer(layer_index),
            layer_index,
            random_seed: None,
        })
        .map(|engine| engine.state().clone())
        .unwrap_or_else(|_| self.engine_state())
    }
}

/// A layer's Step Rate row: the pulses per behavior step, shown as a note unit.
pub(super) fn step_rate_menu_item(key: String, pulses: u32) -> crate::native_menu::NativeMenuItem {
    crate::native_menu::NativeMenuItem {
        label: "Step Rate".into(),
        breadcrumb: None,
        key: Some(key),
        value: crate::native_menu::NativeMenuValue::Enum {
            options: crate::timing_units::NOTE_UNIT_OPTIONS
                .iter()
                .copied()
                .map(String::from)
                .collect(),
            selected: crate::timing_units::note_unit_selection_index(
                crate::timing_units::note_unit_from_pulses(pulses),
            ),
        },
        children: vec![],
        pick: crate::native_menu::NativeMenuPick::None,
    }
}

pub(super) fn behavior_target_menu_item(
    layer_index: usize,
    behavior: platform_core::NativeBehavior,
    config: &Value,
    state: &platform_core::NativeBehaviorState,
    item: BehaviorConfigItem,
) -> Option<crate::native_menu::NativeMenuItem> {
    let key = format!("layers.{layer_index}.build.{}.{}", behavior.id(), item.key);
    match item.item_type {
        BehaviorConfigItemType::Number => Some(crate::native_menu::NativeMenuItem {
            label: item.label,
            breadcrumb: None,
            key: Some(key),
            value: crate::native_menu::NativeMenuValue::Number {
                value: config
                    .get(&item.key)
                    .and_then(Value::as_i64)
                    .map(|value| value as i32)
                    .or_else(|| behavior_state_number_default(&item.key, state))
                    .or_else(|| {
                        serialized_behavior_state_number_default(behavior, state, &item.key)
                    })
                    .unwrap_or(item.min.unwrap_or(0)),
                min: item.min.unwrap_or(0),
                max: item.max.unwrap_or(127),
                step: item.step.unwrap_or(1),
                curve: Default::default(),
            },
            children: vec![],
            pick: crate::native_menu::NativeMenuPick::None,
        }),
        BehaviorConfigItemType::Action => Some(crate::native_menu::NativeMenuItem {
            label: item.label,
            breadcrumb: None,
            key: Some(key),
            value: crate::native_menu::NativeMenuValue::Action(NativeMenuAction::BehaviorAction(
                item.key,
            )),
            children: vec![],
            pick: crate::native_menu::NativeMenuPick::None,
        }),
        BehaviorConfigItemType::Bool => Some(crate::native_menu::NativeMenuItem {
            label: item.label,
            breadcrumb: None,
            key: Some(key),
            value: crate::native_menu::NativeMenuValue::Bool {
                value: config
                    .get(&item.key)
                    .and_then(Value::as_bool)
                    .or_else(|| serialized_behavior_state_bool_default(behavior, state, &item.key))
                    .unwrap_or(false),
            },
            children: vec![],
            pick: crate::native_menu::NativeMenuPick::None,
        }),
        BehaviorConfigItemType::Enum => enum_target_menu_item(key, behavior, config, state, item),
    }
}

fn enum_target_menu_item(
    key: String,
    behavior: platform_core::NativeBehavior,
    config: &Value,
    state: &platform_core::NativeBehaviorState,
    item: BehaviorConfigItem,
) -> Option<crate::native_menu::NativeMenuItem> {
    let options = item.options.unwrap_or_default();
    let serialized_default = serialized_behavior_state_enum_default(behavior, state, &item.key);
    let selected_value = config
        .get(&item.key)
        .and_then(Value::as_str)
        .or(serialized_default.as_deref())
        .unwrap_or_else(|| options.first().map(String::as_str).unwrap_or(""));
    let selected = options
        .iter()
        .position(|option| option == selected_value)
        .unwrap_or(0);
    Some(crate::native_menu::NativeMenuItem {
        label: item.label,
        breadcrumb: None,
        key: Some(key),
        value: crate::native_menu::NativeMenuValue::Enum { options, selected },
        children: vec![],
        pick: crate::native_menu::NativeMenuPick::None,
    })
}

fn behavior_state_number_default(
    key: &str,
    state: &platform_core::NativeBehaviorState,
) -> Option<i32> {
    match (key, state) {
        ("lengthSteps", platform_core::NativeBehaviorState::Looper(state)) => {
            Some(state.length_steps as i32)
        }
        _ => None,
    }
}

fn serialized_behavior_state_number_default(
    behavior: platform_core::NativeBehavior,
    state: &platform_core::NativeBehaviorState,
    key: &str,
) -> Option<i32> {
    platform_core::world_setting(&behavior.serialize(state).ok()?, key)?
        .as_i64()
        .map(|value| value as i32)
}

fn serialized_behavior_state_bool_default(
    behavior: platform_core::NativeBehavior,
    state: &platform_core::NativeBehaviorState,
    key: &str,
) -> Option<bool> {
    platform_core::world_setting(&behavior.serialize(state).ok()?, key)?.as_bool()
}

fn serialized_behavior_state_enum_default(
    behavior: platform_core::NativeBehavior,
    state: &platform_core::NativeBehaviorState,
    key: &str,
) -> Option<String> {
    platform_core::world_setting(&behavior.serialize(state).ok()?, key)?
        .as_str()
        .map(str::to_owned)
}

/// The layer of a Build target (`layers.N.build.*` or `layers.N.algorithmStep`); a Link or Play
/// key on a layer is an ordinary menu row.
pub(super) fn parse_generated_behavior_target_layer_index(key: &str) -> Option<usize> {
    let rest = key.strip_prefix("layers.")?;
    let (index, field) = rest.split_once('.')?;
    if field != "algorithmStep" && !field.starts_with("build.") {
        return None;
    }
    index.parse().ok()
}
