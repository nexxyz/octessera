use super::super::{InstrumentType, MixerRoute, NativeRunner};

impl NativeRunner {
    pub(super) fn commit_behavior_structural_draft(&mut self) -> Result<(), String> {
        let Some(behavior_id) = self.menu.selected_behavior().map(|value| value.to_string()) else {
            return Ok(());
        };
        let previous_layer_label = self
            .layers
            .get(self.active_layer_index)
            .map(|layer| format!("L{}: {}", self.active_layer_index + 1, layer.name));
        let changed = self.apply_behavior_selection(&behavior_id)?;
        self.update_active_layer_menu_label(previous_layer_label.as_deref());
        self.update_active_behavior_selector();
        self.update_active_build_menu_items();
        if changed {
            self.mark_fast_autosave_dirty();
        }
        Ok(())
    }

    pub(in crate::native_runner) fn select_behavior(
        &mut self,
        behavior_id: &str,
    ) -> Result<(), String> {
        let previous_layer_label = self
            .layers
            .get(self.active_layer_index)
            .map(|layer| format!("L{}: {}", self.active_layer_index + 1, layer.name));
        let changed = self.apply_behavior_selection(behavior_id)?;
        self.update_active_layer_menu_label(previous_layer_label.as_deref());
        self.update_active_behavior_selector();
        self.update_active_build_menu_items();
        let _ = self.menu.focus_item_key("behaviorId");
        if changed {
            self.mark_fast_autosave_dirty();
        }
        Ok(())
    }

    pub(in crate::native_runner) fn select_layer_behavior(
        &mut self,
        layer_index: usize,
        behavior_id: &str,
    ) -> Result<(), String> {
        if layer_index == self.active_layer_index {
            return self.select_behavior(behavior_id);
        }
        let previous_label = self
            .layers
            .get(layer_index)
            .map(|layer| format!("L{}: {}", layer_index + 1, layer.name));
        let changed = self.apply_layer_behavior_selection(layer_index, behavior_id)?;
        self.update_layer_menu_label(layer_index, previous_label.as_deref());
        self.update_inactive_layer_build_menu_items(layer_index);
        self.with_menu_config(|menu, config| menu.show_behavior_bindings(config));
        if changed {
            self.mark_fast_autosave_dirty();
        }
        Ok(())
    }

    fn update_active_layer_menu_label(&mut self, previous_label: Option<&str>) {
        self.update_layer_menu_label(self.active_layer_index, previous_label);
        self.menu.replace_group_label_containing_direct_key(
            "behaviorId",
            &format!(
                "L{}: {}",
                self.active_layer_index + 1,
                self.layers
                    .get(self.active_layer_index)
                    .map(|layer| layer.name.as_str())
                    .unwrap_or_else(|| self.active_behavior().id())
            ),
        );
    }

    pub(super) fn update_layer_menu_label(
        &mut self,
        layer_index: usize,
        previous_label: Option<&str>,
    ) {
        let Some(name) = self.layers.get(layer_index).map(|layer| layer.name.clone()) else {
            return;
        };
        self.menu
            .set_text_value_for_key(&format!("layers.{layer_index}.name"), &name);
        let next_label = format!("L{}: {name}", layer_index + 1);
        if let Some(previous_label) = previous_label {
            self.menu.replace_label(previous_label, &next_label);
        }
    }

    fn update_active_build_menu_items(&mut self) {
        let items = self.build_menu_items();
        self.menu
            .show_active_layer_build_items(self.active_layer_index, items, None);
        self.with_menu_config(|menu, config| menu.show_behavior_bindings(config));
    }

    /// Shows an inactive layer's Build rows after its behavior changed.
    fn update_inactive_layer_build_menu_items(&mut self, layer_index: usize) {
        let items = self.build_menu_items_for_layer(layer_index);
        self.menu.show_layer_build_items(layer_index, items);
    }

    pub(super) fn commit_instrument_type_structural_draft(&mut self, index: usize) {
        let key = format!("instruments.{index}.type");
        let Some(kind) = self
            .menu
            .value_for_key(&key)
            .and_then(|kind| InstrumentType::from_wire_name(&kind))
        else {
            return;
        };
        if !self.change_instrument_type(index, kind) {
            return;
        }
        self.rebase_and_recompose_modulation_key(&key);
        self.land_held_instrument_values(index);
        let open_path = self.menu.open_path_rows();
        self.show_instrument_identity_rows(index);
        self.menu.keep_open_path(&open_path);
        self.queue_instrument_slot_config(index);
        self.mark_fast_autosave_dirty();
    }

    pub(super) fn commit_instrument_route_structural_draft(&mut self, index: usize) {
        let key = format!("instruments.{index}.mixer.route");
        let Some(route) = self
            .menu
            .value_for_key(&key)
            .and_then(|route| MixerRoute::from_wire_name(&route))
        else {
            return;
        };
        if self
            .instruments
            .get(index)
            .is_some_and(|instrument| instrument.route != route)
        {
            self.rebase_and_recompose_modulation_key(&key);
        }
        if self.set_instrument_route(index, route) {
            self.show_instrument_rows_keeping_cursor(index);
        }
    }

    pub(in crate::native_runner) fn set_instrument_route(
        &mut self,
        index: usize,
        route: MixerRoute,
    ) -> bool {
        let Some(instrument) = self.instruments.get_mut(index) else {
            return false;
        };
        if instrument.route == route {
            return false;
        }
        instrument.route = route;
        self.commit_full_configuration_runtime_plan();
        self.mark_fast_autosave_dirty();
        true
    }
}
