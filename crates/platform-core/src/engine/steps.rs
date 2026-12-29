//! The two halves of a layer's step, which know nothing of each other: its behavior moves the world,
//! and what plays reads the tiles, with a scan line or without one by their changes.

use super::{to_snapshot, unplayed_presses, NativeLayerEngine, NativeTickResult};
use crate::behavior::{BehaviorContext, BehaviorRenderModel};
use crate::interpretation::{
    interpret_grid_step, interpret_scan_step, GridSnapshot, TileTriggerIntent,
};
use crate::mapping::{map_intents_to_musical_events, TriggerAction};

impl NativeLayerEngine {
    pub fn tick(&mut self) -> Result<NativeTickResult, String> {
        self.tick_filtered(|_| true)
    }

    pub fn tick_filtered(
        &mut self,
        filter_intent: impl FnMut(&TileTriggerIntent) -> bool,
    ) -> Result<NativeTickResult, String> {
        let before = self.model()?;
        self.move_world()?;
        self.play_step(Some(before), filter_intent)
    }

    /// Steps the behavior, which plays nothing by itself.
    pub fn move_world(&mut self) -> Result<(), String> {
        let behavior = self.behavior;
        let state = self.state.clone();
        self.state = self
            .random
            .scope(|| behavior.on_tick(state, &mut BehaviorContext::new()))?;
        Ok(())
    }

    /// Plays the tiles as they are and moves nothing in the world: the scan line reads them, or
    /// without a line the changes since `moved_from` play, what the grid was before the behavior
    /// stepped. With none the world stood still, and only presses since the last step changed any.
    pub fn play_step(
        &mut self,
        moved_from: Option<BehaviorRenderModel>,
        mut filter_intent: impl FnMut(&TileTriggerIntent) -> bool,
    ) -> Result<NativeTickResult, String> {
        let mut after = self.model()?;
        if moved_from.is_none() {
            after.trigger_types = None;
        }
        let scanning = self.interpretation_profile.scans();
        // A new page's first lit column is a downbeat, not a Hold; the old page's Offs still go.
        let page = self.state.pages().map(|pages| pages.playing);
        let page_turned = page != std::mem::replace(&mut self.page_played, page) && scanning;
        let stable = page_turned
            || (scanning || self.behavior.reports_stable_tiles())
                && self.mapping_config.stable.action != TriggerAction::None;
        let next = to_snapshot(&after);
        let intents = if scanning {
            self.read_scan_line(&next, stable)
        } else {
            let previous = moved_from.map_or_else(|| next.clone(), |before| to_snapshot(&before));
            self.read_changes(&previous, &next, stable)
        };
        // From here on a tile plays as the one whose mapping it has, at its own intensity.
        let intents = intents
            .into_iter()
            .map(|mut intent| {
                if page_turned && intent.kind == crate::TileTriggerKind::Stable {
                    intent.kind = crate::TileTriggerKind::Activate;
                }
                intent.intensity = after.tile_intensity(intent.x, intent.y);
                self.with_mapping_tile(intent)
            })
            .filter(|intent| filter_intent(intent))
            .collect::<Vec<_>>();
        let mut mapped = map_intents_to_musical_events(&intents, &self.mapping_config);
        if scanning {
            self.tile_notes.forget_dark(&after.tiles);
            self.tile_notes
                .note_played(&mut mapped, &self.mapping_config, false);
        } else {
            self.tile_notes.note_strikes(&intents, &after.tiles);
            self.tile_notes
                .note_played(&mut mapped, &self.mapping_config, true);
        }
        self.tile_notes.note_unstamped_offs(&mapped.unstamped_offs);
        self.start_line_at(self.tick.saturating_add(1));
        Ok(NativeTickResult {
            events: mapped.events,
            mapped_intents: mapped.intents,
            event_intents: mapped.event_intents.into_iter().map(Some).collect(),
            unstamped_offs: mapped.unstamped_offs,
            model: after,
        })
    }

    fn read_scan_line(&mut self, next: &GridSnapshot, stable: bool) -> Vec<TileTriggerIntent> {
        let profile = &self.interpretation_profile;
        let intents = interpret_scan_step(&self.scan_line, next, self.tick, profile, stable);
        self.remember_scan_line(next);
        intents
    }

    /// The behavior's own events between two grids, with the presses no step has played yet.
    fn read_changes(
        &mut self,
        previous: &GridSnapshot,
        next: &GridSnapshot,
        stable: bool,
    ) -> Vec<TileTriggerIntent> {
        let profile = &self.interpretation_profile;
        let intents = interpret_grid_step(previous, next, profile, stable);
        let Some(unplayed) = self.unplayed_before.take() else {
            return intents;
        };
        unplayed_presses::fold_unplayed_presses(
            &unplayed,
            previous,
            next,
            profile,
            stable,
            self.behavior.strikes_each_press(),
            intents,
        )
    }
}
