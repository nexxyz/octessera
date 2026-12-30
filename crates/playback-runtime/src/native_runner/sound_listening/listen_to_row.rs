//! The Listen To row of a layer's Build, which only a behavior that listens to the sound shows.

use super::super::menu_apply::fast_values::parse_indexed_key;
use super::super::NativeRunner;
use super::ListenTo;
use crate::native_menu::{NativeMenuItem, NativeMenuPick, NativeMenuValue};

pub(in crate::native_runner) fn listen_to_key(layer_index: usize) -> String {
    format!("layers.{layer_index}.build.listenTo")
}

pub(in crate::native_runner) fn parse_listen_to_key(key: &str) -> Option<usize> {
    let (index, field) = parse_indexed_key(key.strip_prefix("layers.")?)?;
    (field == "build.listenTo").then_some(index)
}

impl NativeRunner {
    pub(in crate::native_runner) fn listen_to_menu_item(
        &self,
        layer_index: usize,
    ) -> Option<NativeMenuItem> {
        let layer = self.layers.get(layer_index)?;
        let form = layer.engine.behavior().hears()?;
        let choices = ListenTo::choices(form);
        let current = layer.listen_to.heard_as(form);
        Some(NativeMenuItem {
            label: "Listen To".into(),
            breadcrumb: None,
            key: Some(listen_to_key(layer_index)),
            value: NativeMenuValue::Enum {
                selected: choices.iter().position(|choice| *choice == current)?,
                options: choices.into_iter().map(ListenTo::wire_name).collect(),
            },
            children: vec![],
            pick: NativeMenuPick::None,
        })
    }

    /// Lets layer `layer_index` listen to the choice named `name`; whether that changed it. A
    /// behavior that does not offer the choice, or does not listen, leaves it as it is.
    pub(in crate::native_runner) fn set_listen_to(
        &mut self,
        layer_index: usize,
        name: &str,
    ) -> bool {
        let Some(layer) = self.layers.get_mut(layer_index) else {
            return false;
        };
        let offered = layer.engine.behavior().hears().map(ListenTo::choices);
        let chosen = ListenTo::from_wire(name)
            .filter(|choice| offered.is_some_and(|offered| offered.contains(choice)));
        match chosen {
            Some(chosen) if chosen != layer.listen_to => {
                layer.listen_to = chosen;
                true
            }
            _ => false,
        }
    }
}
