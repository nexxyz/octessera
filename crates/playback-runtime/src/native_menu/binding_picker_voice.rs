use super::binding_tree::binding_tree_from_menu_item;
use super::instrument_menu_config::instrument_menu_config;
use super::voice::{instrument_group, InstrumentMenuConfig};
use super::{NativeMenuConfig, NativeMenuItem};

pub(super) fn instrument_binding_groups(
    config: &NativeMenuConfig,
    target: &str,
) -> Vec<NativeMenuItem> {
    config
        .instrument_labels
        .iter()
        .enumerate()
        .filter_map(|(index, label)| {
            binding_tree_from_menu_item(&instrument_binding_source(config, index, label), target)
        })
        .collect()
}

pub(super) fn instrument_binding_source(
    config: &NativeMenuConfig,
    index: usize,
    label: &str,
) -> NativeMenuItem {
    instrument_group(InstrumentMenuConfig {
        sample_browser: config
            .sample_browser
            .as_ref()
            .filter(|browser| browser.instrument_slot == index),
        ..instrument_menu_config(config, index, label.to_string())
    })
}
