use crate::native_menu::NativeMenuValue;
use serde_json::{json, Value};
use std::collections::BTreeMap;

use super::behavior_settings::{behavior_default_settings, full_behavior_block};
use super::NativeRunner;

impl NativeRunner {
    /// Layer `layer_index` leaves the behavior it plays for `behavior_id`: its memory keeps every
    /// setting of the old behavior as a patch saves it, unless they are its defaults, and hands
    /// back the new one's, its defaults on its first use.
    pub(super) fn switch_layer_behavior_config(
        &mut self,
        layer_index: usize,
        behavior_id: &str,
    ) -> Value {
        let Some(layer) = self.layers.get_mut(layer_index) else {
            return Value::Null;
        };
        let world = layer.engine.state().full_state().ok();
        let config = std::mem::take(&mut layer.behavior_config);
        let old_config = full_behavior_block(&layer.behavior_id, &config, world.as_ref());
        layer.behavior_memory.switch(
            &layer.behavior_id,
            old_config,
            behavior_id,
            behavior_default_settings,
        )
    }

    /// Takes back a `switch_layer_behavior_config` to `behavior_id` whose world could not start:
    /// the layer plays `previous_id` with the settings it had.
    pub(super) fn undo_behavior_config_switch(
        &mut self,
        layer_index: usize,
        behavior_id: &str,
        config: Value,
        previous_id: &str,
    ) {
        if let Some(layer) = self.layers.get_mut(layer_index) {
            layer.behavior_config = layer.behavior_memory.switch(
                behavior_id,
                config,
                previous_id,
                behavior_default_settings,
            );
        }
    }

    pub(super) fn apply_layer_behavior_config_deltas(
        &mut self,
        layer_index: usize,
        deltas: &[(String, Value)],
    ) -> Result<bool, String> {
        self.apply_layer_behavior_config_deltas_inner(layer_index, deltas, true)
    }

    pub(super) fn apply_layer_behavior_config_deltas_from_modulation(
        &mut self,
        layer_index: usize,
        deltas: &[(String, Value)],
    ) -> Result<bool, String> {
        self.apply_layer_behavior_config_deltas_inner(layer_index, deltas, false)
    }

    fn apply_layer_behavior_config_deltas_inner(
        &mut self,
        layer_index: usize,
        deltas: &[(String, Value)],
        mark_autosave: bool,
    ) -> Result<bool, String> {
        let hidden = self.hidden_settings(layer_index);
        let result = self.change_layer_behavior_config(layer_index, deltas, mark_autosave);
        if self.hidden_settings(layer_index) != hidden {
            self.show_behavior_setting_rows(layer_index);
        }
        result
    }

    fn change_layer_behavior_config(
        &mut self,
        layer_index: usize,
        deltas: &[(String, Value)],
        mark_autosave: bool,
    ) -> Result<bool, String> {
        if !mark_autosave {
            if let Some(changed) = self.set_behavior_settings_in_place(layer_index, deltas) {
                return Ok(changed);
            }
        }
        let behavior_id = self
            .layers
            .get(layer_index)
            .map(|layer| layer.behavior_id.clone())
            .unwrap_or_else(|| "none".into());
        let behavior = platform_core::get_native_behavior(&behavior_id)
            .ok_or_else(|| format!("unsupported native behavior `{behavior_id}`"))?;
        let current = self.layer_behavior_config_ref(layer_index).clone();
        let mut normalized = BTreeMap::new();
        let mut action_settings = BTreeMap::new();
        let mut setting_values = None;
        for (field, value) in deltas {
            let key = format!("layers.{layer_index}.build.{behavior_id}.{field}");
            if behavior.action_setting_keys().contains(&field.as_str()) {
                let value = behavior
                    .fit_action_setting(field, value)
                    .ok_or_else(|| format!("invalid value for behavior config key `{key}`"))?;
                let current =
                    setting_values.get_or_insert_with(|| self.behavior_setting_values(layer_index));
                if !current.contains(&(field.clone(), value.clone())) {
                    action_settings.insert(field.clone(), value);
                }
                continue;
            }
            let Some(item) = self.generated_behavior_target_item(&key) else {
                if mark_autosave {
                    return Err(format!("behavior config key is not active: `{key}`"));
                }
                continue;
            };
            let next_value = normalize_menu_value(&item.value, value)
                .ok_or_else(|| format!("invalid value for behavior config key `{key}`"))?;
            normalized.insert(field.clone(), (next_value, item));
        }
        if normalized.is_empty() && action_settings.is_empty() {
            return Ok(false);
        }
        let editing_key = self
            .menu
            .state
            .editing
            .then(|| self.menu.current_key())
            .flatten();
        let changed = normalized.iter().any(|(field, (next_value, item))| {
            let key = format!("layers.{layer_index}.build.{behavior_id}.{field}");
            let baseline_item = if editing_key == Some(key.as_str()) {
                self.behavior_target_item_for_layer(layer_index, &key)
                    .unwrap_or_else(|| item.clone())
            } else {
                item.clone()
            };
            let current_value = current
                .get(field)
                .and_then(|current| normalize_menu_value(&item.value, current))
                .or_else(|| menu_item_value(&baseline_item.value));
            current_value.as_ref() != Some(next_value)
        });
        if !changed && action_settings.is_empty() {
            return Ok(false);
        }

        let fields = normalized
            .keys()
            .chain(action_settings.keys())
            .cloned()
            .collect::<Vec<_>>();
        let mut next = current.as_object().cloned().unwrap_or_default();
        for (field, (value, _)) in normalized {
            next.insert(field, value);
        }
        next.extend(action_settings);
        let next_config = Value::Object(next);
        if mark_autosave {
            self.yield_behavior_config_fields_to_edit(layer_index, &fields);
        }
        let engine_config = next_config.clone();
        let in_place = fields.iter().all(|field| {
            self.layers[layer_index]
                .engine
                .set_behavior_setting(field, &engine_config[field.as_str()])
        });
        if !in_place {
            // A setting the running world can't take restarts it; a hand-made world keeps its
            // pattern even then.
            let saved_state = behavior
                .is_hand_made()
                .then(|| self.serialized_state_for_layer(layer_index).ok())
                .flatten()
                .filter(|state| !state.is_null());
            let shown = self.config_with_shown_settings(layer_index, &engine_config)?;
            self.replace_layer_engine_with_config(
                layer_index,
                behavior,
                self.with_pattern_place(layer_index, &shown),
                saved_state,
            )?;
            self.refresh_behavior_defaults_question(layer_index);
        }
        if mark_autosave {
            self.set_layer_behavior_config(layer_index, engine_config);
            for field in fields {
                let key = format!("layers.{layer_index}.build.{behavior_id}.{field}");
                if let Some(value) = next_config.get(field).cloned() {
                    self.set_behavior_config_menu_value(&key, &value);
                }
            }
        } else {
            self.layers[layer_index].behavior_config = engine_config;
        }
        self.sync_sequencer_page_rows(layer_index);
        if mark_autosave {
            self.mark_fast_autosave_dirty();
        }
        Ok(true)
    }

    /// Sets modulated settings on the layer's running world, keeping the world and its sounding
    /// notes: Some(whether any changed), or None when the behavior has to start over for one.
    fn set_behavior_settings_in_place(
        &mut self,
        layer_index: usize,
        deltas: &[(String, Value)],
    ) -> Option<bool> {
        let layer = self.layers.get_mut(layer_index)?;
        let mut changed = Vec::with_capacity(deltas.len());
        for (field, value) in deltas {
            let value = layer.engine.state().fit_setting(field, value)?;
            if layer.behavior_config.get(field) == Some(&value) {
                continue;
            }
            if !layer.engine.set_behavior_setting(field, &value) {
                return None;
            }
            changed.push((field.clone(), value));
        }
        if !layer.behavior_config.is_object() {
            layer.behavior_config = Value::Object(Default::default());
        }
        if let Value::Object(config) = &mut layer.behavior_config {
            config.extend(changed.iter().cloned());
        }
        Some(!changed.is_empty())
    }

    /// The layer's settings rows (not its actions), plus the settings its actions own without a
    /// row, and their values in the behavior state: what a behavior action may turn. Empty for a looper, whose Punch keeps its mode itself, and for a
    /// behavior without settings rows, so neither pays for a serialization.
    pub(super) fn behavior_setting_values(&self, layer_index: usize) -> Vec<(String, Value)> {
        let Some(layer) = self.layers.get(layer_index) else {
            return Vec::new();
        };
        let behavior = layer.engine.behavior();
        if behavior == platform_core::NativeBehavior::Looper {
            return Vec::new();
        }
        let keys = behavior
            .config_menu(layer.engine.state())
            .ok()
            .flatten()
            .unwrap_or_default()
            .into_iter()
            .filter(|item| item.item_type != platform_core::BehaviorConfigItemType::Action)
            .map(|item| item.key)
            .chain(
                behavior
                    .action_setting_keys()
                    .iter()
                    .map(|key| key.to_string()),
            )
            .collect::<Vec<_>>();
        if keys.is_empty() {
            return Vec::new();
        }
        let Ok(state) = self.serialized_state_for_layer(layer_index) else {
            return Vec::new();
        };
        keys.into_iter()
            .filter_map(|key| Some((key.clone(), state.get(&key)?.clone())))
            .collect()
    }

    /// Keeps the settings a behavior action turned, such as Gravity Dir or the wind direction, in the
    /// layer's behavior config, so the next settings change starts from them instead of turning
    /// them back.
    pub(super) fn keep_behavior_action_settings(
        &mut self,
        layer_index: usize,
        before: &[(String, Value)],
        behavior_id: &str,
    ) {
        if before.is_empty() {
            return;
        }
        let changed = self
            .behavior_setting_values(layer_index)
            .into_iter()
            .filter(|setting| !before.contains(setting))
            .collect::<Vec<_>>();
        if changed.is_empty() {
            return;
        }
        let mut config = self
            .layer_behavior_config(layer_index)
            .as_object()
            .cloned()
            .unwrap_or_default();
        for (key, value) in changed {
            self.set_behavior_config_menu_value(
                &format!("layers.{layer_index}.build.{behavior_id}.{key}"),
                &value,
            );
            config.insert(key, value);
        }
        self.set_layer_behavior_config(layer_index, Value::Object(config));
    }

    /// The layer's config with every settings row it does not read filled from the running world
    /// (under the name the world keeps it as), which is what the menu shows for it: a shipped
    /// patch holds those values only in its saved world, and a rebuild from the bare config
    /// would start them over at their defaults.
    pub(super) fn config_with_shown_settings(
        &self,
        layer_index: usize,
        config: &Value,
    ) -> Result<Value, String> {
        let engine = &self.layers[layer_index].engine;
        let mut shown = config.as_object().cloned().unwrap_or_default();
        let state = self.serialized_state_for_layer(layer_index)?;
        let menu = engine
            .behavior()
            .config_menu(engine.state())?
            .unwrap_or_default();
        for item in menu {
            let read = shown
                .get(&item.key)
                .is_some_and(|value| match item.item_type {
                    platform_core::BehaviorConfigItemType::Number => value.as_i64().is_some(),
                    platform_core::BehaviorConfigItemType::Bool => value.is_boolean(),
                    platform_core::BehaviorConfigItemType::Enum => value.is_string(),
                    platform_core::BehaviorConfigItemType::Action => true,
                });
            if !read {
                if let Some(value) = platform_core::world_setting(&state, &item.key) {
                    shown.insert(item.key, value.clone());
                }
            }
        }
        Ok(Value::Object(shown))
    }

    /// Whether a pattern restarted with `config` keeps its pressed edits: they are made by hand,
    /// so new settings keep them, but a new Cycle moves where they repeat and clears them.
    pub(super) fn restart_keeps_pattern_edits(&self, layer_index: usize, config: &Value) -> bool {
        let cycle = config.get("cycleLength").and_then(Value::as_u64);
        matches!(
            self.layers.get(layer_index).map(|layer| layer.engine.state()),
            Some(platform_core::NativeBehaviorState::Pattern(state))
                if cycle.is_none_or(|cycle| cycle == u64::from(state.cycle_length))
        )
    }

    /// A pattern's place in its cycle follows the transport, so new settings keep it, and its
    /// pressed edits as `restart_keeps_pattern_edits` says.
    fn with_pattern_place(&self, layer_index: usize, config: &Value) -> Value {
        let state = match self
            .layers
            .get(layer_index)
            .map(|layer| layer.engine.state())
        {
            Some(platform_core::NativeBehaviorState::Pattern(state)) => state,
            _ => return config.clone(),
        };
        let keeps_edits = self.restart_keeps_pattern_edits(layer_index, config);
        let mut config = config.as_object().cloned().unwrap_or_default();
        config.insert("phase".into(), json!(state.phase));
        if keeps_edits {
            config.insert("edits".into(), json!(state.edits));
        }
        Value::Object(config)
    }

    pub(super) fn apply_behavior_config_menu_key(&mut self, key: &str) -> Result<bool, String> {
        let Some((layer_index, field)) = self.active_behavior_setting(key) else {
            return Err(format!("behavior config key is not active: `{key}`"));
        };
        let Some(item) = self.generated_behavior_target_item(key) else {
            return Err(format!("missing behavior config menu item: `{key}`"));
        };
        let value = menu_value_for_item(&self.menu, key, &item.value)
            .ok_or_else(|| format!("behavior config key has no menu value: `{key}`"))?;
        self.apply_layer_behavior_config_deltas(layer_index, &[(field.into(), value)])
    }

    pub(super) fn set_layer_behavior_config(&mut self, layer_index: usize, config: Value) {
        if let Some(layer) = self.layers.get_mut(layer_index) {
            layer.behavior_config = config;
        }
    }

    pub(super) fn layer_behavior_config(&self, layer_index: usize) -> Value {
        self.layers
            .get(layer_index)
            .map(|layer| layer.behavior_config.clone())
            .unwrap_or(Value::Null)
    }

    fn layer_behavior_config_ref(&self, layer_index: usize) -> &Value {
        self.layers
            .get(layer_index)
            .map(|layer| &layer.behavior_config)
            .unwrap_or(&self.active_layer().behavior_config)
    }

    pub(super) fn restore_behavior_config_menu_value(&mut self, key: &str) {
        let Some((layer_index, field)) = self.active_behavior_setting(key) else {
            return;
        };
        let Some(value) = self
            .layer_behavior_config(layer_index)
            .get(field)
            .cloned()
            .or_else(|| {
                self.serialized_state_for_layer(layer_index)
                    .ok()
                    .and_then(|state| state.get(field).cloned())
            })
        else {
            return;
        };
        self.set_behavior_config_menu_value(key, &value);
    }

    pub(super) fn set_behavior_config_menu_value(&mut self, key: &str, value: &Value) {
        let Some(item) = self.menu.item_for_key(key) else {
            return;
        };
        match item.value {
            NativeMenuValue::Number { .. } => {
                if let Some(value) = value.as_i64().and_then(|value| i32::try_from(value).ok()) {
                    self.menu.set_number_value_for_key(key, value);
                }
            }
            NativeMenuValue::Bool { .. } => {
                if let Some(value) = value.as_bool() {
                    self.menu.set_bool_value_for_key(key, value);
                }
            }
            NativeMenuValue::Enum { .. } => {
                if let Some(value) = value.as_str() {
                    self.menu.set_enum_value_for_key(key, value);
                }
            }
            _ => {}
        }
    }
}

fn menu_value_for_item(
    menu: &super::NativeMenuModel,
    key: &str,
    item: &NativeMenuValue,
) -> Option<Value> {
    match item {
        NativeMenuValue::Number { .. } => menu.number_for_key(key).map(Value::from),
        NativeMenuValue::Bool { .. } => menu.value_for_key(key).map(|value| json!(value == "true")),
        NativeMenuValue::Enum { .. } => menu.value_for_key(key).map(Value::String),
        _ => None,
    }
}

fn menu_item_value(item: &NativeMenuValue) -> Option<Value> {
    match item {
        NativeMenuValue::Number { value, .. } => Some(Value::from(*value)),
        NativeMenuValue::Bool { value } => Some(Value::Bool(*value)),
        NativeMenuValue::Enum {
            options, selected, ..
        } => options.get(*selected).cloned().map(Value::String),
        _ => None,
    }
}

fn normalize_menu_value(item: &NativeMenuValue, value: &Value) -> Option<Value> {
    match item {
        NativeMenuValue::Number { min, max, step, .. } => {
            let value = value.as_f64()?;
            let step = f64::from(*step).max(1.0);
            let value = ((value / step).round() * step).clamp(f64::from(*min), f64::from(*max));
            Some(if value.fract() == 0.0 {
                json!(value as i64)
            } else {
                json!(value)
            })
        }
        NativeMenuValue::Bool { .. } => value.as_bool().map(Value::Bool),
        NativeMenuValue::Enum { options, .. } => {
            let value = value.as_str()?;
            options
                .iter()
                .any(|option| option == value)
                .then(|| json!(value))
        }
        _ => None,
    }
}
