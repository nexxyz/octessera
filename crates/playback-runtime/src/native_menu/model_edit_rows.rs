//! Edits that reshape other rows update only those rows in place, including their copies in
//! the shared parameter tree: a full menu rebuild costs hundreds of milliseconds on the boards.

use super::binding_behavior::{behavior_binding_groups, BEHAVIOR_BINDING_GROUP};
use super::binding_picker::labelled_binding;
use super::binding_picker_rows::{
    show_picker_binding, update_instrument_bindings, update_play_fx_bindings, update_shape_bindings,
};
use super::binding_tree::binding_tree_from_menu_item;
use super::click_picker::{
    is_behavior_action_row_key, name_click_pickers_from_menu, show_click_binding, ClickPickerSlot,
};
use super::link::{link_instrument_options, link_mappings_mut};
use super::link_axis::{axis_group, intensity_group};
use super::link_sections::scanning_group;
use super::model_root::{instrument_item, instrument_item_label};
use super::model_search::{
    find_item_by_key, find_item_by_key_mut, find_item_path_by_key,
    replace_group_children_containing_direct_key, replace_group_label_containing_direct_key,
    update_items,
};
use super::note_mapping::{note_mapping_binding_rows, note_mapping_group};
use super::play::play_fx_page_children;
use super::play_faders::show_fader_tile_behavior_actions;
use super::section_labels::{BUILD_LABEL, LINK_LABEL, SHAPE_LABEL};
use super::system_aux::{click_none_key, show_aux_click_behavior_actions};
use super::{
    NativeMenuAction, NativeMenuConfig, NativeMenuItem, NativeMenuModel, NativeMenuValue,
    NativeParamBindingSpec,
};
use crate::native_runner::NativeLinkLayer;

impl NativeMenuModel {
    /// Shows a parameter picker's binding: its label and its Current and Range rows.
    pub fn show_param_binding(&mut self, target: &str, binding: Option<&NativeParamBindingSpec>) {
        let Some(picker) = find_item_by_key_mut(&mut self.root, target) else {
            return;
        };
        let binding = binding.map(|binding| {
            let binding = labelled_binding(binding, &picker.children);
            if binding.label.is_none() {
                labelled_binding(&binding, &self.parameter_tree)
            } else {
                binding
            }
        });
        show_picker_binding(picker, target, binding.as_ref());
    }

    /// Shows an Aux click binding on its Click or S+Click picker, named `bound_label` when its
    /// list does not hold the action.
    pub fn show_aux_click_binding(
        &mut self,
        index: usize,
        shifted: bool,
        action: Option<&NativeMenuAction>,
        bound_label: Option<String>,
    ) {
        let mut path = Vec::new();
        if !find_item_path_by_key(&self.root, &click_none_key(index, shifted), &mut path) {
            return;
        }
        let open_path = self.open_path_rows();
        let picker = path[..path.len() - 1]
            .iter()
            .fold(&mut self.root, |node, index| &mut node.children[*index]);
        show_click_binding(
            picker,
            ClickPickerSlot::Aux { index, shifted },
            action,
            bound_label,
        );
        name_click_pickers_from_menu(&mut self.root, &self.parameter_tree);
        self.reopen_path_rows(&open_path);
    }

    /// Shows a layer's Build `items` in its group, reached by its fixed place under Build.
    pub fn show_layer_build_items(&mut self, layer_index: usize, items: Vec<NativeMenuItem>) {
        if let Some(layer) = self
            .root
            .children
            .iter_mut()
            .find(|item| item.label == BUILD_LABEL)
            .and_then(|build| build.children.get_mut(layer_index))
        {
            layer.children = items;
        }
    }

    /// Adds and drops rows of a layer's Build group so that it lists `items`; a row it already
    /// shows stays as it is, an edit in progress on it included.
    pub fn show_layer_setting_rows(&mut self, layer_index: usize, mut items: Vec<NativeMenuItem>) {
        let open_path = self.open_path_rows();
        if let Some(layer) = self
            .root
            .children
            .iter()
            .find(|item| item.label == BUILD_LABEL)
            .and_then(|build| build.children.get(layer_index))
        {
            for item in &mut items {
                if let Some(shown) = layer
                    .children
                    .iter()
                    .find(|shown| shown.key.is_some() && shown.key == item.key)
                {
                    item.clone_from(shown);
                }
            }
        }
        self.show_layer_build_items(layer_index, items);
        self.keep_open_path(&open_path);
    }

    /// Shows a layer switch or a behavior pick in place: the active layer's Build `items` in its
    /// Build group and its behavior actions in the Aux Click and Tile Map Action pickers, and the
    /// `previous` layer's rows in its group. A layer switch is a live gesture, so each group is
    /// reached by its section path, not a menu-wide search.
    pub fn show_active_layer_build_items(
        &mut self,
        layer_index: usize,
        items: Vec<NativeMenuItem>,
        previous: Option<(usize, Vec<NativeMenuItem>)>,
    ) {
        let open_path = self.open_path_rows();
        let selected = self.current_key().map(str::to_owned);
        let selected_runs_action = self
            .current_siblings()
            .get(self.state.cursor)
            .is_some_and(|item| matches!(item.value, NativeMenuValue::Action(_)));
        if let Some(mappings) = self
            .root
            .children
            .iter_mut()
            .find(|item| item.label == LINK_LABEL)
            .and_then(link_mappings_mut)
        {
            show_aux_click_behavior_actions(mappings, layer_index, &items);
        }
        show_fader_tile_behavior_actions(&mut self.root, layer_index, &items);
        if let Some((previous_index, previous_items)) = previous {
            self.show_layer_build_items(previous_index, previous_items);
        }
        self.show_layer_build_items(layer_index, items);
        let refound = self.reopen_path_rows(&open_path);
        if let Some(key) = selected.filter(|_| !refound) {
            self.refocus_swapped_row(&key, selected_runs_action, open_path.len() - 1);
        }
        self.sync_open_picker();
        self.clamp_cursor_to_siblings();
    }

    /// Places the cursor whose row with `key` the swap took away. Build keeps the cursor in its
    /// layer group, where the active layer's unscoped rows now belong to another: a lost `Beh.` or
    /// `Step Rate` stays at its place, where the same row of the other list sits, and a lost
    /// action returns to `Beh.`. A Behavior row the new list drops returns to its picker's row.
    fn refocus_swapped_row(&mut self, key: &str, runs_action: bool, depth: usize) {
        let in_build = self
            .state
            .stack
            .first()
            .and_then(|section| self.root.children.get(*section))
            .is_some_and(|section| section.label == BUILD_LABEL);
        if in_build {
            if runs_action {
                self.state.cursor = 0;
            }
            return;
        }
        if is_behavior_action_row_key(key) && depth >= 2 {
            self.state.stack.truncate(depth - 1);
            self.state.cursor = self.state.stack.pop().unwrap_or(0);
            self.state.editing = false;
        }
    }

    pub fn show_play_fx_rows(&mut self, config: &NativeMenuConfig) {
        let open_path = self.open_path_rows();
        if let Some(page) = find_item_by_key_mut(&mut self.root, "play.page.fx") {
            page.children = play_fx_page_children(config);
        }
        update_play_fx_bindings(&mut self.parameter_tree, config);
        self.refresh_open_picker();
        self.keep_open_path(&open_path);
    }

    pub fn show_instrument_rows(&mut self, config: &NativeMenuConfig, index: usize) {
        let type_key = format!("instruments.{index}.type");
        let item = self
            .root
            .children
            .iter_mut()
            .find(|item| item.label == SHAPE_LABEL)
            .and_then(|shape| {
                shape.children.iter_mut().find(|slot| {
                    slot.children
                        .iter()
                        .any(|row| row.key.as_deref() == Some(type_key.as_str()))
                })
            });
        if let (Some(item), Some(label)) = (item, config.instrument_labels.get(index)) {
            let name_key = format!("instruments.{index}.name");
            let name_cursor = match find_item_by_key(item, &name_key).map(|name| &name.value) {
                Some(NativeMenuValue::Text { cursor, .. }) => *cursor,
                _ => 0,
            };
            *item = instrument_item(config, index, label);
            if let Some(NativeMenuValue::Text { value, cursor, .. }) =
                find_item_by_key_mut(item, &name_key).map(|name| &mut name.value)
            {
                *cursor = name_cursor.min(value.chars().count() + 1);
            }
        }
        update_instrument_bindings(&mut self.parameter_tree, config, index);
        self.refresh_open_picker();
        self.clamp_cursor_to_siblings();
    }

    /// The overview label shows an instrument's type and route or MIDI channel.
    pub fn show_instrument_label(&mut self, config: &NativeMenuConfig, index: usize) {
        if let Some(label) = config.instrument_labels.get(index) {
            replace_group_label_containing_direct_key(
                &mut self.root,
                &format!("instruments.{index}.type"),
                &instrument_item_label(config, index, label),
            );
        }
    }

    /// Offers each layer's current behavior's targets in the pickers' Build group after a layer's
    /// behavior changes.
    pub fn show_behavior_bindings(&mut self, config: &NativeMenuConfig) {
        self.parameter_tree
            .retain(|group| group.key.as_deref() != Some(BEHAVIOR_BINDING_GROUP));
        if let Some(group) = behavior_binding_groups(config, "") {
            self.parameter_tree.insert(0, group);
        }
        self.refresh_open_picker();
    }

    /// Refreshes the parameter-picker copies of a Shape group (`FX Buses`, `Global FX`) after
    /// its own rows were updated in place.
    pub fn show_shape_group_bindings(&mut self, label: &str) {
        let source = self
            .root
            .children
            .iter()
            .find(|item| item.label == SHAPE_LABEL)
            .and_then(|shape| shape.children.iter().find(|item| item.label == label))
            .cloned();
        if let Some(source) = source {
            update_shape_bindings(&mut self.parameter_tree, &source);
            self.refresh_open_picker();
        }
    }

    /// An instrument's name and type also show in the Link instrument choices and the Aux
    /// Sample Assign rows.
    pub fn show_instrument_identity(&mut self, config: &NativeMenuConfig, index: usize) {
        self.show_instrument_rows(config, index);
        let options = link_instrument_options(&config.instrument_labels);
        let sample_assign = format!(".click.sample.{index}");
        let label = config.instrument_labels.get(index);
        if let Some(link) = self
            .root
            .children
            .iter_mut()
            .find(|item| item.label == LINK_LABEL)
        {
            update_items(link, &mut |item| {
                let Some(key) = item.key.as_deref() else {
                    return;
                };
                if key.ends_with(&sample_assign) {
                    if let Some(label) = label {
                        item.label.clone_from(label);
                    }
                } else if super::format::is_link_instrument_key(key) {
                    if let NativeMenuValue::Enum { options: shown, .. } = &mut item.value {
                        shown.clone_from(&options);
                    }
                }
            });
        }
        self.clamp_cursor_to_siblings();
    }

    pub fn show_link_scanning_rows(&mut self, layer_index: usize, sense: &NativeLinkLayer) {
        let open_path = self.open_path_rows();
        let prefix = format!("layers.{layer_index}.link");
        let scanning = scanning_group(&prefix, sense);
        replace_group_children_containing_direct_key(
            &mut self.root,
            &format!("{prefix}.scanMode"),
            &scanning.children,
        );
        self.keep_open_path(&open_path);
    }

    /// Shows Note Mapping's Scale or Stamp rows, and offers its Vel Levels to the binding
    /// pickers in Stamp mode only, after its Mode changes.
    pub fn show_note_mapping_rows(&mut self, layer_index: usize, sense: &NativeLinkLayer) {
        let open_path = self.open_path_rows();
        let prefix = format!("layers.{layer_index}.link");
        let note_mapping = note_mapping_group(layer_index, &prefix, sense);
        replace_group_children_containing_direct_key(
            &mut self.root,
            &format!("{prefix}.pitch.mode"),
            &note_mapping.children,
        );
        let rows = note_mapping_binding_rows(layer_index, &prefix, sense);
        if let Some(bindings) = binding_tree_from_menu_item(&rows, "") {
            for group in &mut self.parameter_tree {
                replace_group_children_containing_direct_key(
                    group,
                    &format!(".{prefix}.pitch.root"),
                    &bindings.children,
                );
            }
        }
        self.refresh_open_picker();
        self.keep_open_path(&open_path);
    }

    /// Shows or hides an axis or Intensity group's lane rows after their `Enabled` changes.
    pub fn show_link_axis_rows(&mut self, layer_index: usize, sense: &NativeLinkLayer) {
        let open_path = self.open_path_rows();
        let prefix = format!("layers.{layer_index}.link");
        let groups = [
            axis_group(&format!("{prefix}.x"), "", &sense.x),
            axis_group(&format!("{prefix}.y"), "", &sense.y),
            intensity_group(&format!("{prefix}.intensity"), &sense.intensity),
        ];
        for rows in &groups {
            for group in rows.children.iter().filter(|row| !row.children.is_empty()) {
                if let Some(enabled) = group.children.first().and_then(|row| row.key.as_deref()) {
                    replace_group_children_containing_direct_key(
                        &mut self.root,
                        enabled,
                        &group.children,
                    );
                }
            }
        }
        self.keep_open_path(&open_path);
    }

    /// Rows replaced in place can remove the page that is open; then `key` takes the focus.
    pub fn keep_focus_on_open_page(&mut self, key: &str) {
        let mut node = &self.root;
        for index in &self.state.stack {
            match node.children.get(*index) {
                Some(next) if !next.children.is_empty() => node = next,
                _ => {
                    self.focus_item_key(key);
                    return;
                }
            }
        }
    }

    pub fn keep_focus_on_key(&mut self, key: &str) {
        if self.current_key() == Some(key) {
            return;
        }
        let editing = self.state.editing;
        if self.focus_item_key(key) {
            self.state.editing = editing;
        }
    }
}
