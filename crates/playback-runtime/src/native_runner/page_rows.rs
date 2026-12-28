use super::NativeRunner;
use serde_json::Value;

impl NativeRunner {
    /// Keeps the config and rows that show the page in view, on a layer whose behavior has pages,
    /// on that page, so the rows show what the behavior turned to and the next settings edit
    /// keeps that page.
    pub(in crate::native_runner) fn sync_page_rows(&mut self, layer_index: usize) {
        let Some(layer) = self.layers.get_mut(layer_index) else {
            return;
        };
        let Some((x, y)) = layer.engine.state().page_in_view() else {
            return;
        };
        let Value::Object(config) = &mut layer.behavior_config else {
            return;
        };
        let mut changed = Vec::new();
        for (field, page) in [("pageX", x), ("pageY", y)] {
            let page = Value::from(page);
            if config.get(field) != Some(&page) {
                config.insert(field.into(), page.clone());
                changed.push((field, page));
            }
        }
        if changed.is_empty() {
            return;
        }
        for (field, page) in changed {
            let key = self.behavior_setting_key(layer_index, field);
            self.show_value(&key, &page);
        }
    }
}
