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
        let is_looper_punch = behavior_id == "looper" && action_type == "toggleMode";
        let before = self.behavior_setting_values(layer_index);
        let result = self.layer_engine_input_result(
            layer_index,
            DeviceInput::BehaviorAction(BehaviorActionInput {
                action_type: action_type.clone(),
            }),
        )?;
        self.keep_behavior_action_settings(layer_index, &before, &behavior_id);
        if is_looper_punch {
            self.sync_looper_mode_config_after_punch(layer_index);
        }
        if let Some(answer) = self.behavior_action_answer(layer_index, &action_type) {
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

    fn sync_looper_mode_config_after_punch(&mut self, layer_index: usize) {
        let state = self
            .layers
            .get(layer_index)
            .map(|layer| layer.engine.state().clone());
        let Some(platform_core::NativeBehaviorState::Looper(state)) = state else {
            return;
        };
        let config = self.layer_behavior_config(layer_index);
        let mut object = config.as_object().cloned().unwrap_or_default();
        object.insert("mode".into(), Value::from(state.mode.as_str()));
        self.set_layer_behavior_config(layer_index, Value::Object(object));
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
