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
        let behavior_id = self
            .layers
            .get(layer_index)
            .map(|layer| layer.behavior_id.as_str())
            .unwrap_or("none");
        let mut items = vec![
            self.behavior_selector_menu_item_for_layer(layer_index),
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
                label: "Layer Label".into(),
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
        ];
        items.extend(
            self.behavior_target_items_for_layer(layer_index)
                .into_iter()
                .filter(|item| {
                    !matches!(item.value, crate::native_menu::NativeMenuValue::Action(_))
                }),
        );
        if behavior_id != "none" {
            items.push(self.seeded_menu_item(layer_index));
        }
        items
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
        let mut items = vec![
            self.behavior_selector_menu_item(),
            crate::native_menu::NativeMenuItem {
                label: "Auto Label".into(),
                breadcrumb: None,
                key: Some(format!("layers.{}.autoName", self.active_layer_index)),
                value: crate::native_menu::NativeMenuValue::Bool {
                    value: self
                        .layers
                        .get(self.active_layer_index)
                        .map(|layer| layer.auto_name)
                        .unwrap_or(true),
                },
                children: vec![],
                pick: crate::native_menu::NativeMenuPick::None,
            },
            crate::native_menu::NativeMenuItem {
                label: "Layer Label".into(),
                breadcrumb: None,
                key: Some(format!("layers.{}.name", self.active_layer_index)),
                value: crate::native_menu::NativeMenuValue::Text {
                    value: self
                        .layers
                        .get(self.active_layer_index)
                        .map(|layer| layer.name.clone())
                        .unwrap_or_else(|| self.active_behavior().id().into()),
                    max_len: 32,
                    cursor: 0,
                },
                children: vec![],
                pick: crate::native_menu::NativeMenuPick::None,
            },
        ];

        if self.active_behavior().id() == "none" {
            return items;
        }

        items.push(crate::native_menu::NativeMenuItem {
            label: "Step Rate".into(),
            breadcrumb: None,
            key: Some("algorithmStep".into()),
            value: crate::native_menu::NativeMenuValue::Enum {
                options: crate::timing_units::NOTE_UNIT_OPTIONS
                    .iter()
                    .copied()
                    .map(String::from)
                    .collect(),
                selected: crate::timing_units::note_unit_selection_index(
                    crate::timing_units::note_unit_from_pulses(
                        self.layer_step_rate_pulses(self.active_layer_index),
                    ),
                ),
            },
            children: vec![],
            pick: crate::native_menu::NativeMenuPick::None,
        });

        if let Ok(Some(config_items)) = self.active_behavior().config_menu(&self.engine_state()) {
            for item in config_items {
                if let Some(menu_item) = self.behavior_menu_item(item) {
                    items.push(menu_item);
                }
            }
        }

        items.push(self.seeded_menu_item(self.active_layer_index));
        items.push(crate::native_menu::NativeMenuItem {
            label: "Reset".into(),
            breadcrumb: None,
            key: Some("behavior.reset".into()),
            value: crate::native_menu::NativeMenuValue::Action(NativeMenuAction::ResetBehavior),
            children: vec![],
            pick: crate::native_menu::NativeMenuPick::None,
        });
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

    pub(super) fn behavior_menu_item(
        &self,
        item: BehaviorConfigItem,
    ) -> Option<crate::native_menu::NativeMenuItem> {
        let key = format!(
            "layers.{}.build.behaviorConfig.{}",
            self.active_layer_index, item.key
        );
        match item.item_type {
            BehaviorConfigItemType::Number => Some(crate::native_menu::NativeMenuItem {
                label: item.label,
                breadcrumb: None,
                key: Some(key.clone()),
                value: crate::native_menu::NativeMenuValue::Number {
                    value: self
                        .behavior_config_number(&item.key)
                        .or_else(|| self.behavior_state_number_default(&item.key))
                        .or_else(|| {
                            serialized_behavior_state_number_default(
                                self.active_behavior(),
                                &self.engine_state(),
                                &item.key,
                            )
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
                value: crate::native_menu::NativeMenuValue::Action(
                    NativeMenuAction::BehaviorAction(item.key),
                ),
                children: vec![],
                pick: crate::native_menu::NativeMenuPick::None,
            }),
            BehaviorConfigItemType::Bool => Some(crate::native_menu::NativeMenuItem {
                label: item.label,
                breadcrumb: None,
                key: Some(key),
                value: crate::native_menu::NativeMenuValue::Bool {
                    value: self
                        .active_layer()
                        .behavior_config
                        .get(&item.key)
                        .and_then(Value::as_bool)
                        .or_else(|| {
                            serialized_behavior_state_bool_default(
                                self.active_behavior(),
                                &self.engine_state(),
                                &item.key,
                            )
                        })
                        .unwrap_or(false),
                },
                children: vec![],
                pick: crate::native_menu::NativeMenuPick::None,
            }),
            BehaviorConfigItemType::Enum => {
                let options = item.options.unwrap_or_default();
                let serialized_default = serialized_behavior_state_enum_default(
                    self.active_behavior(),
                    &self.engine_state(),
                    &item.key,
                );
                let selected_value = self
                    .active_layer()
                    .behavior_config
                    .get(&item.key)
                    .and_then(Value::as_str)
                    .or_else(|| self.behavior_state_enum_default(&item.key))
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
        }
    }

    pub(super) fn behavior_config_number(&self, key: &str) -> Option<i32> {
        self.active_layer()
            .behavior_config
            .get(key)
            .and_then(|value| value.as_i64())
            .map(|value| value as i32)
    }

    fn behavior_state_number_default(&self, key: &str) -> Option<i32> {
        self.behavior_state_number_default_for_state(key, &self.engine_state())
    }

    fn behavior_state_number_default_for_state(
        &self,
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

    fn behavior_state_enum_default(&self, key: &str) -> Option<&'static str> {
        self.behavior_state_enum_default_for_state(key, &self.engine_state())
    }

    fn behavior_state_enum_default_for_state(
        &self,
        key: &str,
        state: &platform_core::NativeBehaviorState,
    ) -> Option<&'static str> {
        match (
            key,
            super::looper_config::effective_looper_mode(
                &self.active_layer().behavior_config,
                state,
            ),
        ) {
            ("mode", Some(mode)) if mode == "play" => Some("play"),
            ("mode", Some(_)) => Some("overdub"),
            _ => None,
        }
    }
}

pub(super) fn serialized_behavior_state_number_default(
    behavior: platform_core::NativeBehavior,
    state: &platform_core::NativeBehaviorState,
    key: &str,
) -> Option<i32> {
    behavior
        .serialize(state)
        .ok()?
        .get(key)?
        .as_i64()
        .map(|value| value as i32)
}

pub(super) fn serialized_behavior_state_bool_default(
    behavior: platform_core::NativeBehavior,
    state: &platform_core::NativeBehaviorState,
    key: &str,
) -> Option<bool> {
    behavior.serialize(state).ok()?.get(key)?.as_bool()
}

pub(super) fn serialized_behavior_state_enum_default(
    behavior: platform_core::NativeBehavior,
    state: &platform_core::NativeBehaviorState,
    key: &str,
) -> Option<String> {
    behavior
        .serialize(state)
        .ok()?
        .get(key)?
        .as_str()
        .map(str::to_owned)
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
