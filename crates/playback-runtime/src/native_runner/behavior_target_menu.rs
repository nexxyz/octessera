use super::modulation::parse_layer_algorithm_step_binding_key;
use super::sound_listening::parse_listen_to_key;
use super::*;
use crate::native_menu::NativeMenuPick;

impl NativeRunner {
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
        if parse_listen_to_key(key).is_some() {
            return self.listen_to_menu_item(layer_index);
        }
        let behavior = platform_core::get_native_behavior(behavior_id)?;
        let (_, field) = self
            .active_behavior_setting(key)
            .filter(|(layer, _)| *layer == layer_index)?;
        let layer = self.layers.get(layer_index)?;
        let state = layer.engine.state();
        let item = state
            .config_menu()
            .into_iter()
            .find(|item| item.key == field)?;
        behavior_target_menu_item(layer_index, behavior, &layer.behavior_config, state, item)
    }

    pub(super) fn behavior_target_items_for_layer(
        &self,
        layer_index: usize,
    ) -> Vec<crate::native_menu::NativeMenuItem> {
        let Some(layer) = self
            .layers
            .get(layer_index)
            .filter(|layer| layer.behavior_id != "none")
        else {
            return vec![];
        };
        let mut items = vec![step_rate_menu_item(
            format!("layers.{layer_index}.algorithmStep"),
            self.layer_step_rate_pulses(layer_index),
        )];
        items.extend(self.listen_to_menu_item(layer_index));
        let Some(behavior) = platform_core::get_native_behavior(&layer.behavior_id) else {
            return items;
        };
        let state = layer.engine.state();
        items.extend(state.config_menu().into_iter().filter_map(|item| {
            behavior_target_menu_item(layer_index, behavior, &layer.behavior_config, state, item)
        }));
        items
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
    let pick = item
        .shown_while
        .map_or(NativeMenuPick::None, NativeMenuPick::ShownWhile);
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
                    .or_else(|| world_number_setting(state, &item.key))
                    .unwrap_or(item.min.unwrap_or(0)),
                min: item.min.unwrap_or(0),
                max: item.max.unwrap_or(127),
                step: item.step.unwrap_or(1),
                curve: Default::default(),
            },
            children: vec![],
            pick,
        }),
        BehaviorConfigItemType::Action => Some(crate::native_menu::NativeMenuItem {
            label: item.label,
            breadcrumb: None,
            key: Some(key),
            value: crate::native_menu::NativeMenuValue::Action(NativeMenuAction::BehaviorAction(
                item.key,
            )),
            children: vec![],
            pick,
        }),
        BehaviorConfigItemType::Bool => Some(crate::native_menu::NativeMenuItem {
            label: item.label,
            breadcrumb: None,
            key: Some(key),
            value: crate::native_menu::NativeMenuValue::Bool {
                value: config
                    .get(&item.key)
                    .and_then(Value::as_bool)
                    .or_else(|| world_bool_setting(state, &item.key))
                    .unwrap_or(false),
            },
            children: vec![],
            pick,
        }),
        BehaviorConfigItemType::Enum => enum_target_menu_item(key, pick, config, state, item),
    }
}

fn enum_target_menu_item(
    key: String,
    pick: NativeMenuPick,
    config: &Value,
    state: &platform_core::NativeBehaviorState,
    item: BehaviorConfigItem,
) -> Option<crate::native_menu::NativeMenuItem> {
    let options = item.options.unwrap_or_default();
    let world_value = world_enum_setting(state, &item.key);
    let selected_value = config
        .get(&item.key)
        .and_then(Value::as_str)
        .or(world_value.as_deref())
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
        pick,
    })
}

fn world_number_setting(state: &platform_core::NativeBehaviorState, key: &str) -> Option<i32> {
    state
        .full_state()
        .ok()?
        .get(key)?
        .as_i64()
        .map(|value| value as i32)
}

fn world_bool_setting(state: &platform_core::NativeBehaviorState, key: &str) -> Option<bool> {
    state.full_state().ok()?.get(key)?.as_bool()
}

fn world_enum_setting(state: &platform_core::NativeBehaviorState, key: &str) -> Option<String> {
    state
        .full_state()
        .ok()?
        .get(key)?
        .as_str()
        .map(str::to_owned)
}

/// The layer of a Build target, a behavior setting, `layers.N.algorithmStep` or
/// `layers.N.build.listenTo`; any other key on a layer, such as its Seeded, is an ordinary menu row.
pub(super) fn parse_generated_behavior_target_layer_index(key: &str) -> Option<usize> {
    if let Some((layer_index, _, _)) = parse_behavior_setting_key(key) {
        return Some(layer_index);
    }
    parse_layer_algorithm_step_binding_key(key).or_else(|| parse_listen_to_key(key))
}
