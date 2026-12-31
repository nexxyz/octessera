use super::binding_tree::{binding_group_from_items, binding_tree_from_menu_item};
use super::model_root::seed_item;
use super::section_labels::BUILD_LABEL;
use super::{keyed_group, NativeMenuConfig, NativeMenuItem};

pub(super) const BEHAVIOR_BINDING_GROUP: &str = "binding.group.behavior_params";

pub(super) fn behavior_binding_groups(config: &NativeMenuConfig) -> NativeMenuItem {
    let children = config
        .layer_labels
        .iter()
        .enumerate()
        .filter_map(|(layer_index, label)| {
            let items = config
                .layer_rows
                .behavior_target_items_for_layer(layer_index);
            binding_group_from_items(label, &items)
        })
        .chain(binding_tree_from_menu_item(&seed_item(config)))
        .collect();
    keyed_group(BUILD_LABEL, BEHAVIOR_BINDING_GROUP, children)
}
