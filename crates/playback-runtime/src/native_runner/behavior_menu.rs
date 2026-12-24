use super::behavior_target_menu::{behavior_target_menu_item, step_rate_menu_item};
use super::*;

impl NativeRunner {
    pub(super) fn build_menu_items_by_layer(&self) -> Vec<Vec<crate::native_menu::NativeMenuItem>> {
        (0..self.layers.len())
            .map(|layer_index| {
                if layer_index == self.active_layer_index {
                    self.build_menu_items()
                } else {
                    self.build_menu_items_for_layer(layer_index)
                }
            })
            .collect()
    }

    pub(super) fn build_menu_items_for_layer(
        &self,
        layer_index: usize,
    ) -> Vec<crate::native_menu::NativeMenuItem> {
        let mut items = vec![self.behavior_selector_menu_item_for_layer(layer_index)];
        items.extend(
            self.behavior_target_items_for_layer(layer_index)
                .into_iter()
                .filter(|item| {
                    !matches!(item.value, crate::native_menu::NativeMenuValue::Action(_))
                        && !self.hides_setting_row(item)
                }),
        );
        if self
            .layers
            .get(layer_index)
            .is_some_and(|layer| layer.behavior_id != "none")
        {
            items.push(self.seeded_menu_item(layer_index));
        }
        items.extend(self.layer_name_menu_items(layer_index));
        items
    }

    /// Whether `item` is a behavior setting its layer hides for now.
    fn hides_setting_row(&self, item: &crate::native_menu::NativeMenuItem) -> bool {
        item.key
            .as_deref()
            .and_then(|key| self.active_behavior_setting(key))
            .is_some_and(|(layer, field)| self.hidden_settings(layer).contains(&field))
    }

    pub(super) fn hidden_settings(&self, layer_index: usize) -> &'static [&'static str] {
        self.layers
            .get(layer_index)
            .map_or(&[], |layer| layer.engine.state().hidden_settings())
    }

    /// Shows the rows a change of layer `layer_index`'s settings revealed and drops those it hid.
    pub(super) fn show_behavior_setting_rows(&mut self, layer_index: usize) {
        let items = if layer_index == self.active_layer_index {
            self.build_menu_items()
        } else {
            self.build_menu_items_for_layer(layer_index)
        };
        self.menu.show_layer_setting_rows(layer_index, items);
    }

    /// A layer's Auto Label and Name rows, below its behavior's own as in Shape.
    fn layer_name_menu_items(&self, layer_index: usize) -> [crate::native_menu::NativeMenuItem; 2] {
        let behavior_id = self
            .layers
            .get(layer_index)
            .map(|layer| layer.behavior_id.as_str())
            .unwrap_or("none");
        [
            crate::native_menu::NativeMenuItem {
                label: "Auto Label".into(),
                breadcrumb: None,
                key: Some(format!("layers.{layer_index}.autoName")),
                value: crate::native_menu::NativeMenuValue::Bool {
                    value: self
                        .layers
                        .get(layer_index)
                        .map(|layer| layer.auto_name)
                        .unwrap_or(true),
                },
                children: vec![],
                pick: crate::native_menu::NativeMenuPick::None,
            },
            crate::native_menu::NativeMenuItem {
                label: "Name".into(),
                breadcrumb: None,
                key: Some(format!("layers.{layer_index}.name")),
                value: crate::native_menu::NativeMenuValue::Text {
                    value: self
                        .layers
                        .get(layer_index)
                        .map(|layer| layer.name.clone())
                        .unwrap_or_else(|| behavior_id.into()),
                    max_len: 32,
                    cursor: 0,
                },
                children: vec![],
                pick: crate::native_menu::NativeMenuPick::None,
            },
        ]
    }

    fn seeded_menu_item(&self, layer_index: usize) -> crate::native_menu::NativeMenuItem {
        crate::native_menu::NativeMenuItem {
            label: "Seeded".into(),
            breadcrumb: None,
            key: Some(format!("layers.{layer_index}.build.seeded")),
            value: crate::native_menu::NativeMenuValue::Bool {
                value: self
                    .layers
                    .get(layer_index)
                    .map(|layer| layer.seeded)
                    .unwrap_or(false),
            },
            children: vec![],
            pick: crate::native_menu::NativeMenuPick::None,
        }
    }

    pub(super) fn build_menu_items(&self) -> Vec<crate::native_menu::NativeMenuItem> {
        let layer_index = self.active_layer_index;
        let mut items = vec![self.behavior_selector_menu_item_for_layer(layer_index)];
        let behavior = self.active_behavior();
        if behavior.id() == "none" {
            items.extend(self.layer_name_menu_items(layer_index));
            return items;
        }
        items.push(step_rate_menu_item(
            "algorithmStep".into(),
            self.layer_step_rate_pulses(layer_index),
        ));
        let state = self.engine_state();
        if let Ok(Some(config_items)) = behavior.config_menu(&state) {
            let config = &self.active_layer().behavior_config;
            let hidden = state.hidden_settings();
            items.extend(
                config_items
                    .into_iter()
                    .filter(|item| !hidden.contains(&item.key.as_str()))
                    .filter_map(|item| {
                        behavior_target_menu_item(layer_index, behavior, config, &state, item)
                    }),
            );
        }
        items.push(self.seeded_menu_item(layer_index));
        items.extend(self.layer_name_menu_items(layer_index));
        items.push(crate::native_menu::NativeMenuItem {
            label: "Reset".into(),
            breadcrumb: None,
            key: Some("behavior.reset".into()),
            value: crate::native_menu::NativeMenuValue::Action(NativeMenuAction::ResetBehavior),
            children: vec![],
            pick: crate::native_menu::NativeMenuPick::None,
        });
        items.push(crate::native_menu::typed_slot::defaults_item(
            "behavior",
            crate::native_menu::TypedSlot::Behavior(layer_index),
        ));
        items
    }

    fn behavior_selector_menu_item(&self) -> crate::native_menu::NativeMenuItem {
        self.behavior_selector_menu_item_for_layer(self.active_layer_index)
    }

    fn behavior_selector_menu_item_for_layer(
        &self,
        layer_index: usize,
    ) -> crate::native_menu::NativeMenuItem {
        let behavior_id = self
            .layers
            .get(layer_index)
            .map(|layer| layer.behavior_id.as_str())
            .unwrap_or_else(|| self.active_behavior().id());
        let catalog = platform_core::behavior_catalog();
        let active = |is_active: bool| {
            if is_active {
                crate::native_menu::NativeMenuPick::Active
            } else {
                crate::native_menu::NativeMenuPick::None
            }
        };
        let children = platform_core::behavior_categories()
            .iter()
            .map(|category| crate::native_menu::NativeMenuItem {
                label: format!("[{}]", category.label),
                breadcrumb: None,
                key: Some(format!("behavior.category.{}", category.id)),
                value: crate::native_menu::NativeMenuValue::Group,
                children: std::iter::once(crate::native_menu::NativeMenuItem {
                    label: "..".into(),
                    breadcrumb: None,
                    key: None,
                    value: crate::native_menu::NativeMenuValue::Action(
                        NativeMenuAction::NavigateBack,
                    ),
                    children: vec![],
                    pick: crate::native_menu::NativeMenuPick::None,
                })
                .chain(
                    catalog
                        .iter()
                        .filter(|entry| entry.category_id == category.id)
                        .map(|entry| crate::native_menu::NativeMenuItem {
                            label: entry.label.into(),
                            breadcrumb: None,
                            key: None,
                            value: crate::native_menu::NativeMenuValue::Action(
                                if layer_index == self.active_layer_index {
                                    NativeMenuAction::SelectBehavior(entry.id.into())
                                } else {
                                    NativeMenuAction::SelectLayerBehavior {
                                        layer_index,
                                        behavior_id: entry.id.into(),
                                    }
                                },
                            ),
                            children: vec![],
                            pick: active(entry.id == behavior_id),
                        }),
                )
                .collect(),
                pick: active(
                    catalog
                        .iter()
                        .any(|entry| entry.category_id == category.id && entry.id == behavior_id),
                ),
            })
            .collect();
        crate::native_menu::NativeMenuItem {
            label: behavior_selector_label(behavior_id),
            breadcrumb: None,
            key: Some(if layer_index == self.active_layer_index {
                "behaviorId".into()
            } else {
                format!("layers.{layer_index}.behaviorId")
            }),
            value: crate::native_menu::NativeMenuValue::Group,
            children,
            pick: crate::native_menu::NativeMenuPick::Value,
        }
    }

    pub(super) fn update_active_behavior_selector(&mut self) {
        let selector = self.behavior_selector_menu_item();
        self.menu.set_item_for_key("behaviorId", selector);
    }

    pub(super) fn layer_labels(&self) -> Vec<String> {
        self.layers
            .iter()
            .enumerate()
            .map(|(index, layer)| format!("L{}: {}", index + 1, layer.name))
            .collect()
    }

    pub(super) fn engine_state(&self) -> platform_core::NativeBehaviorState {
        self.active_engine().state().clone()
    }
}

fn behavior_selector_label(behavior_id: &str) -> String {
    format!("Beh.: {}", behavior_display_label(behavior_id))
}

/// A behavior's catalog label (`fractal explorer`), which also names an auto-labelled layer.
pub(super) fn behavior_display_label(behavior_id: &str) -> String {
    platform_core::behavior_catalog()
        .iter()
        .find(|entry| entry.id == behavior_id)
        .map_or(behavior_id, |entry| entry.label)
        .into()
}

mod actions;
