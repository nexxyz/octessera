//! The page settings of a layer whose behavior has pages (`platform_core::Pages`). A page picked for
//! playing waits for Launch At (see `launch`), while under Prepare a pick turns only the page the
//! grid shows, at once. The menu rows follow what the behavior turned to.

use super::algorithm::LayerClock;
use super::native_layer::NativeLayer;
use super::NativeRunner;
use platform_core::{PAGE_X, PAGE_Y, PREPARE};
use serde_json::Value;

impl NativeLayer {
    /// The page the layer plays as the player set it, also one that still waits; None without pages.
    fn page_as_set(&self) -> Option<(usize, usize)> {
        let pages = self.engine.state().pages()?;
        Some(self.waiting_page.map_or(pages.playing, |(page, _)| page))
    }

    /// The layer's behavior settings as a patch keeps them: on the page that plays, not on one that
    /// waits or that Prepare only shows.
    pub(super) fn behavior_config_as_set(&self) -> Value {
        let mut config = self.behavior_config.clone();
        let pages = self.engine.state().pages();
        if let (Some(pages), Value::Object(config)) = (pages, &mut config) {
            if config.remove(PREPARE).is_some() || self.waiting_page.is_some() {
                let (x, y) = pages.playing;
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

    /// Has layer `index` play page `page`, which the player picked, at Launch At, or at once while a
    /// press does not wait; the page that plays takes a waiting one back.
    fn pick_page(&mut self, index: usize, page: (usize, usize)) {
        let pulse = self.launch_pulse(index, LayerClock::Behavior);
        let layer = &mut self.layers[index];
        let pages = layer.engine.state().pages();
        layer.waiting_page = pages
            .map(|pages| (pages.fitted(page), pages.playing))
            .and_then(|(page, playing)| (page != playing).then_some((page, pulse)));
        if !self.presses_wait() {
            self.take_up_waiting_page(index);
        }
    }

    /// Lets layer `index` play the page that waited, if one did.
    pub(super) fn take_up_waiting_page(&mut self, index: usize) {
        let layer = &mut self.layers[index];
        if let Some((page, _)) = layer.waiting_page.take() {
            layer.engine.turn_page(page);
            self.mark_fast_autosave_dirty();
        }
    }

    /// Has layer `index` play the page due where its behavior was put, so its scan line reads it
    /// too; a paused behavior turns to it only as it goes on.
    pub(super) fn play_page_due(&mut self, index: usize) {
        if self.transport.layer_clocks[index].behavior.paused {
            return;
        }
        self.layers[index].engine.play_page_due();
        self.sync_page_rows(index);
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
        layer.waiting_page = layer.waiting_page.and_then(|(waiting, pulse)| {
            let page = pages.fitted(waiting);
            let turned_to = pages.advances && page == waiting;
            (page != pages.playing || turned_to).then_some((page, pulse))
        });
        let waiting = layer.waiting_page.map(|(page, _)| page);
        let seen = pages.prepared.or(waiting);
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
