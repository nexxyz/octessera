use platform_core::{
    KeptAtRestart, NativeBehavior, NativeLayerEngine, NativeLayerEngineConfig, RandomSeed,
};
use serde_json::{Map, Value};

use super::algorithm::LayerClock;
use super::held_keys::Spares;
use super::NativeRunner;

impl NativeRunner {
    pub(super) fn replace_layer_engine_with_config(
        &mut self,
        layer_index: usize,
        behavior: NativeBehavior,
        behavior_config: Value,
        saved_state: Option<Value>,
    ) -> Result<(), String> {
        let state = saved_state.map(|state| state_with_behavior_config(state, &behavior_config));
        self.install_layer_engine(
            layer_index,
            behavior,
            behavior_config,
            state,
            Spares::Nothing,
        )
        .map(drop)
    }

    /// Ends the layer's notes but for those `spares` leaves down, and returns the engine the new one
    /// replaces.
    fn install_layer_engine(
        &mut self,
        layer_index: usize,
        behavior: NativeBehavior,
        behavior_config: Value,
        state: Option<Value>,
        spares: Spares,
    ) -> Result<NativeLayerEngine, String> {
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
        let line_step = self.transport.layer_clocks[layer_index].line.ticks;
        next_engine.start_line_at(usize::try_from(line_step).unwrap_or(usize::MAX));
        #[cfg(test)]
        {
            self.layer_behavior_rebuilds = self.layer_behavior_rebuilds.saturating_add(1);
        }

        self.drain_layer(layer_index, self.layer_target_slots(layer_index), spares);
        let replaced = std::mem::replace(&mut self.layers[layer_index].engine, next_engine);
        if let RandomSeed::Unseeded(seed) = random_seed {
            self.unseeded_build_seeds[layer_index] = seed;
        }
        Ok(replaced)
    }

    /// Starts layer `layer_index`'s world from a loaded build: its block for `behavior_id`, or
    /// without one the settings its saved world holds, else their defaults, never the settings
    /// the layer had before.
    pub(super) fn replace_layer_engine_from_payload(
        &mut self,
        layer_index: usize,
        behavior_id: &str,
        build: &super::BuildDto,
    ) -> Result<(), String> {
        let behavior = platform_core::get_native_behavior(behavior_id)
            .ok_or_else(|| format!("unsupported native behavior `{behavior_id}`"))?;
        let saved_state = build.saved_state.clone().flatten();
        let mut behavior_config = build.behavior_config(behavior_id).unwrap_or_else(|| {
            super::behavior_settings::full_behavior_block(
                behavior_id,
                &Value::Null,
                saved_state.as_ref(),
            )
        });
        let state = saved_state.map(|state| state_with_behavior_config(state, &behavior_config));
        let read = state.clone().unwrap_or_else(|| behavior_config.clone());
        self.install_layer_engine(
            layer_index,
            behavior,
            behavior_config.clone(),
            state,
            Spares::Nothing,
        )?;
        let unreadable = super::lenient_load::drop_unreadable_fields(
            &mut behavior_config,
            layer_index,
            behavior,
            &read,
            self.layers[layer_index].engine.state(),
        )?;
        self.set_layer_behavior_config(layer_index, behavior_config);
        self.pending.lenient_load_fields.extend(unreadable);
        Ok(())
    }

    /// Starts layer `layer_index`'s world over with the settings the menu shows, keeping what the
    /// player made: a hand-made world its steps or recording, a pattern its pressed edits. The keys
    /// down under a finger or on a Notes In keyboard sound on. The layer goes on at its step, or
    /// where `stand` puts it.
    pub(super) fn restart_layer_world(
        &mut self,
        layer_index: usize,
        config: &Value,
        stand: impl FnOnce(&mut Self),
    ) -> Result<(), String> {
        let shown = self.config_with_shown_settings(layer_index, config)?;
        let engine = &self.layers[layer_index].engine;
        let behavior = engine.behavior();
        let (kept, config) = engine.state().restart_with(shown);
        let saved_state = (kept == KeptAtRestart::World)
            .then(|| self.serialized_state_for_layer(layer_index).ok())
            .flatten()
            .filter(|state| !state.is_null())
            .map(|state| state_with_behavior_config(state, &config));
        let replaced =
            self.install_layer_engine(layer_index, behavior, config, saved_state, Spares::Live)?;
        self.layers[layer_index].engine.take_place(&replaced);
        stand(self);
        Ok(())
    }

    /// Starts layer `layer_index`'s world and its Link's dice over, then puts the layer at its step
    /// with `stand`.
    pub(super) fn start_world_over(
        &mut self,
        layer_index: usize,
        stand: impl FnOnce(&mut Self),
    ) -> Result<(), String> {
        let config = self.layer_behavior_config(layer_index);
        let phase = self.layer_step_phase(layer_index);
        self.layers[layer_index].engine.end_recorded_presses(phase);
        self.restart_layer_world(layer_index, &config, stand)?;
        self.restart_link_random_stream(layer_index);
        self.set_layer_behavior_config(layer_index, config);
        self.sync_page_rows(layer_index);
        self.mark_fast_autosave_dirty();
        Ok(())
    }

    /// Restart Layer and Shift + Back: the world starts over from its first step, in time with the
    /// other layers, or stopped or with Change At at `step` its scan line and counts start over too.
    pub(super) fn restart_layer(&mut self, layer_index: usize) -> Result<(), String> {
        self.start_world_over(layer_index, |runner| {
            let runs = runner.steps_are_running();
            let layer = &mut runner.layers[layer_index];
            if !runs || !layer.link.keeps_time() {
                layer.engine.reset_transport_phase();
            }
            if runs {
                runner.join_in_time(layer_index);
            }
        })
    }

    /// Puts layer `layer_index`'s scan line and what its behavior counts at its next step.
    pub(super) fn join_in_time(&mut self, layer_index: usize) {
        for clock in LayerClock::ALL {
            self.join_clock_in_time(layer_index, clock);
        }
    }

    /// Has layer `layer_index`'s scan line, or what its behavior counts, play next the step it would
    /// had it run as it does now since the layer's origin, or with Change At at `step` its first.
    pub(super) fn join_clock_in_time(&mut self, layer_index: usize, clock: LayerClock) {
        let step = self.count_steps(layer_index, clock);
        let keeps_time = self.layers[layer_index].link.keeps_time();
        self.go_to_step(layer_index, clock, if keeps_time { step } else { 0 });
    }
}

/// The saved state a layer's new engine restores: `state` with `behavior_config` merged in.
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
