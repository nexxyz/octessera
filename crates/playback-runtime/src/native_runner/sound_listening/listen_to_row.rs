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
        let current = self.listen_to[layer_index].heard_as(form);
        Some(NativeMenuItem {
            label: "Listen To".into(),
            breadcrumb: None,
            key: Some(listen_to_key(layer_index)),
            value: NativeMenuValue::Enum {
                selected: ListenTo::choices(form)
                    .iter()
                    .position(|choice| *choice == current)?,
                options: self.listen_to_choices(layer_index)?,
            },
            children: vec![],
            pick: NativeMenuPick::None,
        })
    }

    /// What the Listen To row of layer `layer_index` offers; None when its behavior does not listen.
    pub(in crate::native_runner) fn listen_to_choices(
        &self,
        layer_index: usize,
    ) -> Option<Vec<String>> {
        let form = self.layers.get(layer_index)?.engine.behavior().hears()?;
        Some(
            ListenTo::choices(form)
                .into_iter()
                .map(ListenTo::wire_name)
                .collect(),
        )
    }

    /// Lets layer `layer_index` listen to the choice named `name`; whether that changed it. A
    /// behavior that does not offer the choice, or does not listen, leaves it as it is.
    pub(in crate::native_runner) fn set_listen_to(
        &mut self,
        layer_index: usize,
        name: &str,
    ) -> bool {
        let Some(layer) = self.layers.get(layer_index) else {
            return false;
        };
        let form = layer.engine.behavior().hears();
        let chosen = ListenTo::from_wire(name)
            .filter(|choice| form.is_some_and(|form| choice.offered_to(form)));
        match chosen {
            Some(chosen) if chosen != self.listen_to[layer_index] => {
                self.listen_to[layer_index] = chosen;
                true
            }
            _ => false,
        }
    }
}
