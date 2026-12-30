use super::super::*;

impl NativeRunner {
    pub(in crate::native_runner) fn trigger_behavior_action(
        &mut self,
        action_type: String,
    ) -> Result<(), String> {
        let _ = self.trigger_behavior_action_result(action_type)?;
        Ok(())
    }

    pub(in crate::native_runner) fn trigger_behavior_action_result(
        &mut self,
        action_type: String,
    ) -> Result<platform_core::NativeInputResult, String> {
        self.trigger_layer_behavior_action_result(self.active_layer_index, action_type)
    }

    /// Runs a behavior action on `layer_index`, whichever layer is active.
    pub(in crate::native_runner) fn trigger_layer_behavior_action_result(
        &mut self,
        layer_index: usize,
        action_type: String,
    ) -> Result<platform_core::NativeInputResult, String> {
        let behavior_id = self.layer_behavior_id(layer_index).to_string();
        // A behavior that answers the action names what it turned, so its settings need no compare.
        let answers = self.behavior_action_answer(layer_index, &action_type);
        let before = if answers.is_some() {
            Vec::new()
        } else {
            self.behavior_setting_values(layer_index)
        };
        let result = self.layer_engine_input_result(
            layer_index,
            DeviceInput::BehaviorAction(BehaviorActionInput {
                action_type: action_type.clone(),
            }),
            None,
        )?;
        self.keep_behavior_action_settings(layer_index, &before, &behavior_id);
        if let Some(answer) = self.behavior_action_answer(layer_index, &action_type) {
            if let Some((key, value)) = answer.turned {
                let config = self.layer_behavior_config(layer_index);
                let mut config = config.as_object().cloned().unwrap_or_default();
                config.insert(key.into(), value.into());
                self.set_layer_behavior_config(layer_index, Value::Object(config));
            }
            self.show_toast(answer.toast);
        }
        self.mark_fast_autosave_dirty();
        Ok(result)
    }

    /// What the behavior of `layer_index` says of its action `action_type`, which just ran.
    pub(in crate::native_runner) fn behavior_action_answer(
        &self,
        layer_index: usize,
        action_type: &str,
    ) -> Option<platform_core::ActionAnswer> {
        let layer = self.layers.get(layer_index)?;
        layer.engine.state().action_answer(action_type)
    }

    /// The label of `action_type` on `layer_index` and the question it asks before it runs, for an
    /// action that asks one.
    pub(in crate::native_runner) fn behavior_action_question(
        &self,
        layer_index: usize,
        action_type: &str,
    ) -> Option<(String, &'static str)> {
        let engine = &self.layers.get(layer_index)?.engine;
        let rows = engine.behavior().config_menu(engine.state()).ok()??;
        let row = rows.into_iter().find(|row| row.key == action_type)?;
        Some((row.label, row.asks_first?))
    }

    /// The behavior id of `layer_index`, active or not.
    pub(in crate::native_runner) fn layer_behavior_id(&self, layer_index: usize) -> &str {
        if layer_index == self.active_layer_index {
            self.active_behavior().id()
        } else {
            self.layers
                .get(layer_index)
                .map_or("none", |layer| layer.behavior_id.as_str())
        }
    }

    pub(in crate::native_runner) fn seed_visible_state(&mut self) -> Result<(), String> {
        let layer_index = self.active_layer_index;
        let behavior_id = self
            .layers
            .get(layer_index)
            .map(|layer| layer.behavior_id.clone())
            .unwrap_or_else(|| self.active_behavior().id().into());
        let behavior = platform_core::get_native_behavior(&behavior_id)
            .ok_or_else(|| format!("unsupported native behavior `{behavior_id}`"))?;
        let config = self.layer_behavior_config(layer_index);
        self.replace_layer_engine_with_config(layer_index, behavior, config.clone(), None)?;
        self.set_layer_behavior_config(layer_index, config);
        Ok(())
    }
}
