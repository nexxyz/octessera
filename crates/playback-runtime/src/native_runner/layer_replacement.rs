use platform_core::{NativeBehavior, NativeLayerEngine, NativeLayerEngineConfig, RandomSeed};
use serde_json::{json, Map, Value};

use super::NativeRunner;

impl NativeRunner {
    pub(super) fn replace_layer_engine_with_config(
        &mut self,
        layer_index: usize,
        behavior: NativeBehavior,
        behavior_config: Value,
        saved_state: Option<Value>,
    ) -> Result<(), String> {
        let state = self.state_to_restore(layer_index, behavior, &behavior_config, saved_state);
        self.install_layer_engine(layer_index, behavior, behavior_config, state)
    }

    /// The saved state a layer's new engine restores: `saved_state` with the Looper's current step
    /// and `behavior_config` merged in.
    fn state_to_restore(
        &self,
        layer_index: usize,
        behavior: NativeBehavior,
        behavior_config: &Value,
        saved_state: Option<Value>,
    ) -> Option<Value> {
        let looper_step_index = (behavior.id() == "looper")
            .then(|| self.looper_step_index_for_layer(layer_index))
            .flatten();
        saved_state.map(|mut state| {
            if let Some(step_index) = looper_step_index {
                if let Some(object) = state.as_object_mut() {
                    object.insert("stepIndex".into(), json!(step_index));
                }
            }
            let state = state_with_behavior_config(state, behavior_config);
            if behavior.id() == "looper" {
                super::looper_config::looper_state_with_config(state, behavior_config)
            } else {
                state
            }
        })
    }

    fn install_layer_engine(
        &mut self,
        layer_index: usize,
        behavior: NativeBehavior,
        behavior_config: Value,
        state: Option<Value>,
    ) -> Result<(), String> {
        let random_seed = if self.layers[layer_index].seeded {
            self.layer_random_seed(layer_index)
        } else {
            RandomSeed::Unseeded(super::random_streams::fresh_unseeded_build_seed(
                layer_index,
            ))
        };
        let config = NativeLayerEngineConfig {
            behavior,
            behavior_config,
            interpretation_profile: self.interpretation_profile_for_layer(layer_index),
            mapping_config: self.mapping_config_for_layer(layer_index),
            layer_index,
            random_seed: Some(random_seed),
        };
        let mut next_engine = match state {
            Some(state) => NativeLayerEngine::from_serialized_state(config, state)?,
            None => NativeLayerEngine::new(config)?,
        };
        let layer_tick = self.transport.layer_ticks[layer_index];
        next_engine.set_interpretation_tick(usize::try_from(layer_tick).unwrap_or(usize::MAX));
        #[cfg(test)]
        {
            self.layer_behavior_rebuilds = self.layer_behavior_rebuilds.saturating_add(1);
        }

        self.drain_layer_owned_notes(layer_index);
        if let Some(layer) = self.layers.get_mut(layer_index) {
            layer.engine = next_engine;
        }
        if let RandomSeed::Unseeded(seed) = random_seed {
            self.unseeded_build_seeds[layer_index] = seed;
        }
        Ok(())
    }

    pub(super) fn replace_layer_engine_from_payload(
        &mut self,
        layer_index: usize,
        behavior_id: &str,
        build: &super::BuildDto,
    ) -> Result<(), String> {
        let behavior = platform_core::get_native_behavior(behavior_id)
            .ok_or_else(|| format!("unsupported native behavior `{behavior_id}`"))?;
        let mut behavior_config = match &build.behavior_config {
            Some(config) => config.clone().unwrap_or_default(),
            None => self.layer_behavior_config(layer_index),
        };
        let saved_state = build.saved_state.clone().flatten();
        let state = self.state_to_restore(layer_index, behavior, &behavior_config, saved_state);
        let read = state.clone().unwrap_or_else(|| behavior_config.clone());
        self.install_layer_engine(layer_index, behavior, behavior_config.clone(), state)?;
        let engine = &self.layers[layer_index].engine;
        let loaded = engine.serialized_state()?;
        let menu = behavior.config_menu(engine.state())?.unwrap_or_default();
        let unreadable = platform_core::unreadable_fields(&read, &loaded, &menu);
        if let Value::Object(config) = &mut behavior_config {
            config.retain(|field, _| !unreadable.contains(field));
        }
        self.set_layer_behavior_config(layer_index, behavior_id, behavior_config);
        self.pending
            .lenient_load_fields
            .extend(unreadable.into_iter().map(|field| (layer_index, field)));
        Ok(())
    }

    pub(super) fn reset_layer_behavior(&mut self, layer_index: usize) -> Result<(), String> {
        let behavior_id = self
            .layers
            .get(layer_index)
            .map(|layer| layer.behavior_id.clone())
            .unwrap_or_else(|| "none".into());
        let behavior = platform_core::get_native_behavior(&behavior_id)
            .ok_or_else(|| format!("unsupported native behavior `{behavior_id}`"))?;
        let mut config = match self.layer_behavior_config(layer_index) {
            Value::Object(config) => Value::Object(config),
            _ => json!({}),
        };
        let state = self.serialized_state_for_layer(layer_index)?;
        let menu = behavior
            .config_menu(self.layers[layer_index].engine.state())?
            .unwrap_or_default();
        if let (Value::Object(config), Value::Object(state)) = (&mut config, &state) {
            for item in &menu {
                if item.item_type != platform_core::BehaviorConfigItemType::Action {
                    if let Some(value) = state.get(&item.key) {
                        config.insert(item.key.clone(), value.clone());
                    }
                }
            }
        }
        self.replace_layer_engine_with_config(layer_index, behavior, config.clone(), None)?;
        self.set_layer_behavior_config(layer_index, &behavior_id, config);
        self.mark_fast_autosave_dirty();
        Ok(())
    }

    fn looper_step_index_for_layer(&self, layer_index: usize) -> Option<usize> {
        match self.layers.get(layer_index)?.engine.state() {
            platform_core::NativeBehaviorState::Looper(state) => Some(state.step_index),
            _ => None,
        }
    }
}

fn state_with_behavior_config(state: Value, behavior_config: &Value) -> Value {
    let Value::Object(config) = behavior_config else {
        return state;
    };
    let Value::Object(mut state) = state else {
        return Value::Object(config.clone());
    };
    merge_object(&mut state, config);
    Value::Object(state)
}

fn merge_object(target: &mut Map<String, Value>, overlay: &Map<String, Value>) {
    for (key, value) in overlay {
        match (target.get_mut(key), value) {
            (Some(Value::Object(target)), Value::Object(overlay)) => merge_object(target, overlay),
            _ => {
                target.insert(key.clone(), value.clone());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::state_with_behavior_config;
    use serde_json::json;

    #[test]
    fn behavior_config_overlays_saved_state_without_discarding_dynamic_fields() {
        assert_eq!(
            state_with_behavior_config(
                json!({"generation": 4, "population": 12, "rate": 1}),
                &json!({"rate": 3}),
            ),
            json!({"generation": 4, "population": 12, "rate": 3}),
        );
    }
}
