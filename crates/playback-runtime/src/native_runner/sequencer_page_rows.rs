use super::NativeRunner;
use serde_json::Value;

impl NativeRunner {
    /// Keeps a Sequencer layer's `Page X`/`Page Y` config and rows on the page in view, so the
    /// rows show what Advance turned to and the next settings edit keeps that page.
    pub(in crate::native_runner) fn sync_sequencer_page_rows(&mut self, layer_index: usize) {
        let Some(layer) = self.layers.get_mut(layer_index) else {
            return;
        };
        let Some((page_x, page_y)) = layer.engine.state().page_in_view() else {
            return;
        };
        let Value::Object(config) = &mut layer.behavior_config else {
            return;
        };
        let mut changed = Vec::new();
        for (field, page) in [("pageX", page_x), ("pageY", page_y)] {
            let page = Value::from(page);
            if config.get(field) != Some(&page) {
                config.insert(field.into(), page.clone());
                changed.push((field, page));
            }
        }
        if changed.is_empty() {
            return;
        }
        let config = layer.behavior_config.clone();
        self.remember_layer_behavior_config(layer_index, "sequencer", config);
        for (field, page) in changed {
            let key = format!("layers.{layer_index}.build.behaviorConfig.{field}");
            self.set_behavior_config_menu_value(&key, &page);
        }
    }
}
