//! What a layer's step plays: the scan line reads the tiles, or without one their changes play.

use super::{to_snapshot, unplayed_presses, LayerLink};
use crate::behavior::BehaviorRenderModel;
use crate::interpretation::{
    interpret_grid_step, interpret_scan_step, GridSnapshot, TileTriggerIntent,
};
use crate::layer_tiles::StandingTiles;
use crate::mapping::{map_intents_to_musical_events, TriggerAction};
use crate::NativeTickResult;

impl LayerLink {
    /// Plays the tiles as they stand `now`; see `NativeLayerEngine::play_step`.
    pub(crate) fn play_step(
        &mut self,
        moved_from: Option<BehaviorRenderModel>,
        now: StandingTiles,
        mut filter_intent: impl FnMut(&TileTriggerIntent) -> bool,
    ) -> NativeTickResult {
        let mut after = now.model;
        if moved_from.is_none() {
            after.trigger_types = None;
        }
        let scanning = self.interpretation_profile.scans();
        // A new page's first lit column is a downbeat, not a Hold; the old page's Offs still go.
        let page_turned =
            now.page != std::mem::replace(&mut self.page_played, now.page) && scanning;
        let stable = page_turned
            || (scanning || now.reports_stable)
                && self.mapping_config.stable.action != TriggerAction::None;
        let next = to_snapshot(&after);
        let intents = if scanning {
            self.read_scan_line(&next, stable)
        } else {
            let previous = moved_from.map_or_else(|| next.clone(), |before| to_snapshot(&before));
            self.read_changes(&previous, &next, stable, now.strikes_each_press)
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
        NativeTickResult {
            events: mapped.events,
            mapped_intents: mapped.intents,
            event_intents: mapped.event_intents.into_iter().map(Some).collect(),
            unstamped_offs: mapped.unstamped_offs,
            model: after,
        }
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
        strikes_each_press: bool,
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
            strikes_each_press,
            intents,
        )
    }
}
