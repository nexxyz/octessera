//! The page settings of a layer whose behavior has pages (`platform_core::Pages`). A page picked for
//! playing waits for Change At (see `change_at`), while under Prepare a pick turns only the page the
//! grid shows, at once. The menu rows follow what the behavior turned to.

use super::native_layer::NativeLayer;
use super::NativeRunner;
use platform_core::{PAGE_X, PAGE_Y, PREPARE};
use serde_json::Value;

impl NativeLayer {
    /// The page the layer plays as the player set it, also one that still waits; None without pages.
    fn page_as_set(&self) -> Option<(usize, usize)> {
        let pages = self.engine.state().pages()?;
        Some(self.waiting_page.unwrap_or(pages.playing))
    }

    /// The layer's behavior settings as a patch keeps them: without Prepare, whose page is only
    /// shown, on the page the layer plays.
    pub(super) fn behavior_config_as_set(&self) -> Value {
        let mut config = self.behavior_config.clone();
        if let (Some((x, y)), Value::Object(config)) = (self.page_as_set(), &mut config) {
            if config.remove(PREPARE).is_some() {
                config.insert(PAGE_X.into(), x.into());
                config.insert(PAGE_Y.into(), y.into());
            }
        }
        config
    }
}

impl NativeRunner {
    /// Sets the behavior setting `field` on layer `layer_index`'s running world; false for one the
    /// world must start over for. Prepare going off picks the page it showed for playing, unless the
    /// behavior turns its pages by itself.
    pub(super) fn set_running_behavior_setting(
        &mut self,
        layer_index: usize,
        field: &str,
        value: &Value,
    ) -> bool {
        let layer = &mut self.layers[layer_index];
        let number = value.as_u64().unwrap_or(1) as usize;
        let picked = layer
            .engine
            .state()
            .pages()
            .zip(layer.page_as_set())
            .and_then(|(pages, (x, y))| match (field, pages.prepared) {
                (PAGE_X, None) => Some((number, y)),
                (PAGE_Y, None) => Some((x, number)),
                (PREPARE, Some(seen)) if value == false && !pages.advances => Some(seen),
                _ => None,
            });
        let set =
            picked.is_some() && field != PREPARE || layer.engine.set_behavior_setting(field, value);
        if let Some(page) = picked {
            self.pick_page(layer_index, page);
        }
        set
    }

    /// Moves a waiting page that a smaller canvas left out to the nearest one, and drops it where it
    /// plays already, unless Advance only turned there and may turn on before it comes in. Then keeps
    /// the config and menu rows of a layer whose behavior has pages on the page the grid shows, or
    /// the one that waits to play, and Prepare on what it is, so the next settings edit keeps them.
    pub(in crate::native_runner) fn sync_page_rows(&mut self, layer_index: usize) {
        let Some(layer) = self.layers.get_mut(layer_index) else {
            return;
        };
        let Some(pages) = layer.engine.state().pages() else {
            return;
        };
        layer.waiting_page = layer.waiting_page.and_then(|waiting| {
            let page = pages.fitted(waiting);
            let turned_to = pages.advances && page == waiting;
            (page != pages.playing || turned_to).then_some(page)
        });
        let seen = pages.prepared.or(layer.waiting_page);
        let (x, y) = seen.unwrap_or(pages.playing);
        let Value::Object(config) = &mut layer.behavior_config else {
            return;
        };
        let mut changed = Vec::new();
        let prepares = config
            .contains_key(PREPARE)
            .then(|| (PREPARE, Value::from(pages.prepared.is_some())));
        let shown = [(PAGE_X, Value::from(x)), (PAGE_Y, Value::from(y))];
        for (field, value) in shown.into_iter().chain(prepares) {
            if config.get(field) != Some(&value) {
                config.insert(field.into(), value.clone());
                changed.push((field, value));
            }
        }
        if changed.is_empty() {
            return;
        }
        for (field, value) in changed {
            let key = self.behavior_setting_key(layer_index, field);
            self.show_value(&key, &value);
        }
    }
}
