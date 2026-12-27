//! Behavior actions bound to an Aux click or a Faders action tile: each keeps the layer it was
//! bound on and runs there whichever layer is active.
use super::*;
use crate::native_menu::PlatformAction;
use crate::protocol::RunnerMessage;

impl NativeRunner {
    /// The Build label of `action_type` on the current behavior of `layer_index`, `None` when
    /// that behavior has no such action.
    pub(super) fn layer_behavior_action_label(
        &self,
        layer_index: usize,
        action_type: &str,
    ) -> Option<String> {
        let items = self.layer_behavior_items(layer_index);
        crate::native_menu::behavior_action_label(&items, action_type)
    }

    /// Whether the current behavior of `layer_index` offers `action_type` now, its row shown.
    pub(super) fn layer_behavior_action_active(
        &self,
        layer_index: usize,
        action_type: &str,
    ) -> bool {
        let items = self.layer_behavior_items(layer_index);
        crate::native_menu::behavior_action_shown(&items, action_type)
    }

    fn layer_behavior_items(&self, layer_index: usize) -> Vec<crate::native_menu::NativeMenuItem> {
        if layer_index == self.active_layer_index {
            self.build_menu_items()
        } else {
            self.behavior_target_items_for_layer(layer_index)
        }
    }

    /// The Build label of a bound behavior action or Restart Layer, which a click picker's list of
    /// the active layer's actions may not hold.
    pub(super) fn bound_behavior_action_label(
        &self,
        action: Option<&NativeMenuAction>,
    ) -> Option<String> {
        match action? {
            NativeMenuAction::LayerBehaviorAction {
                layer_index,
                action_type,
            } => self.layer_behavior_action_label(*layer_index, action_type),
            NativeMenuAction::RestartLayer { layer_index } => {
                (self.layer_behavior_id(*layer_index) != "none")
                    .then(|| crate::native_menu::RESTART_LAYER_LABEL.into())
            }
            _ => None,
        }
    }

    /// A click as it is bound: a Build row's behavior action or Restart Layer keeps the layer it
    /// was bound on.
    pub(super) fn bound_click_action(&self, action: NativeMenuAction) -> NativeMenuAction {
        match action {
            NativeMenuAction::BehaviorAction(action_type) => {
                NativeMenuAction::LayerBehaviorAction {
                    layer_index: self.active_layer_index,
                    action_type,
                }
            }
            NativeMenuAction::RestartActiveLayer => NativeMenuAction::RestartLayer {
                layer_index: self.active_layer_index,
            },
            other => other,
        }
    }

    /// Runs a bound click, toasting its label behind `head` when there is one: a behavior action
    /// on its layer, so its notes reach Link and audio, anything else as its menu action.
    pub(super) fn run_bound_click(
        &mut self,
        action: NativeMenuAction,
        head: Option<&str>,
        label: &str,
    ) -> Result<Vec<RunnerMessage>, String> {
        let headed = |text: String| match head {
            Some(head) => format!("{head}: {text}"),
            None => text,
        };
        if !self.bound_action_active(&action) {
            self.show_toast(headed(format!("{label} not active")));
            return self.messages_with_snapshot();
        }
        if self.shows_performance_view()
            && matches!(
                action,
                NativeMenuAction::PlatformEffect(PlatformAction::Signal(_))
            )
        {
            self.show_toast(format!("{}: Not in view", head.unwrap_or(label)));
            return self.messages_with_snapshot();
        }
        let toast = headed(label.to_owned());
        let asks_first = self.confirmation_for_action(&action).is_some();
        if let Some((layer_index, action_type)) =
            self.behavior_click(&action).filter(|_| !asks_first)
        {
            let result =
                self.trigger_layer_behavior_action_result(layer_index, action_type.clone())?;
            let turned = self
                .behavior_action_answer(layer_index, &action_type)
                .and_then(|answer| answer.turned);
            if turned.is_none() {
                self.show_toast(toast);
            }
            return self.messages_with_layer_input_result(layer_index, result);
        }
        let toast_before = self.display.toast_expires_at;
        let confirm_before = self.display.confirm_dialog.is_some();
        let effect = self.execute_menu_action(action)?;
        let answered = self.display.toast_expires_at != toast_before
            || (!confirm_before && self.display.confirm_dialog.is_some());
        if !answered {
            self.show_toast(toast);
        }
        match effect {
            Some(effect) => self.messages_with_effects(vec![effect]),
            None => self.messages_with_snapshot(),
        }
    }

    /// The layer a Restart Layer click starts over, bound or from the Build row.
    pub(super) fn restart_click_layer(&self, action: &NativeMenuAction) -> Option<usize> {
        match action {
            NativeMenuAction::RestartActiveLayer => Some(self.active_layer_index),
            NativeMenuAction::RestartLayer { layer_index } => Some(*layer_index),
            _ => None,
        }
    }

    /// The layer and action type of a behavior click, bound or auto-mapped.
    pub(super) fn behavior_click(&self, action: &NativeMenuAction) -> Option<(usize, String)> {
        match action {
            NativeMenuAction::BehaviorAction(action_type) => {
                Some((self.active_layer_index, action_type.clone()))
            }
            NativeMenuAction::LayerBehaviorAction {
                layer_index,
                action_type,
            } => Some((*layer_index, action_type.clone())),
            _ => None,
        }
    }
}

/// The Build label some behavior gives `action_type`, for a bound click whose layer no longer
/// offers it.
pub(super) fn behavior_action_name(action_type: &str) -> Option<String> {
    platform_core::behavior_catalog().iter().find_map(|entry| {
        let behavior = platform_core::get_native_behavior(entry.id)?;
        let state = behavior.init(Value::Null).ok()?;
        behavior
            .config_menu(&state)
            .ok()??
            .into_iter()
            .find(|item| {
                item.item_type == platform_core::BehaviorConfigItemType::Action
                    && item.key == action_type
            })
            .map(|item| item.label)
    })
}
