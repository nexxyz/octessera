//! Settings and pages set on the running world from outside its grid: the world keeps its place and
//! sounding notes, and the next step plays the tiles another page changed.

use super::NativeLayerEngine;
use crate::behavior::BehaviorRenderModel;
use crate::behaviors::NativeBehaviorState;
use serde_json::Value;

impl NativeLayerEngine {
    /// See `NativeBehaviorState::set_setting`.
    pub fn set_behavior_setting(&mut self, key: &str, value: &Value) -> bool {
        self.set_on_world(|state| state.set_setting(key, value))
    }

    /// Plays page `page`, which the player picked, from the next step on; see `BehaviorWorld`.
    pub fn turn_page(&mut self, page: (usize, usize)) {
        self.set_on_world(|state| state.turn_page(page));
    }

    /// Turns to the page due where `start_world_at` put the behavior.
    pub fn play_page_due(&mut self) {
        self.set_on_world(NativeBehaviorState::play_page_due);
    }

    fn set_on_world<T>(&mut self, set: impl FnOnce(&mut NativeBehaviorState) -> T) -> T {
        let paged = self.state.pages().is_some();
        let before = paged.then(|| self.state.render_model());
        let state = &mut self.state;
        let result = self.random.scope(|| set(state));
        if let Some(before) = before {
            let after = self.state.render_model();
            if after.tiles != before.tiles {
                self.remember_unplayed(&before, &after, &mut Vec::new());
            }
        }
        result
    }

    /// Whether the grid shows what the layer plays, not a page Prepare holds.
    pub(super) fn plays_the_page_seen(&self) -> bool {
        let pages = self.state.pages();
        pages.is_none_or(|pages| pages.seen() == pages.playing)
    }

    /// What the grid shows: the page seen, where the behavior has pages.
    pub fn seen_model(&self) -> BehaviorRenderModel {
        self.state.seen_model()
    }
}
