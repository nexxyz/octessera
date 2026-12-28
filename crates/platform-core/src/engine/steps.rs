//! One step of a layer: its behavior moves the world, and its scan line reads the tiles, or without a
//! line their changes play. Either can step without the other.

use super::{to_snapshot, unplayed_presses, NativeLayerEngine, NativeTickResult};
use crate::behavior::BehaviorContext;
use crate::interpretation::{interpret_grid_step, interpret_scan_step, TileTriggerIntent};
use crate::mapping::{map_intents_to_musical_events, TriggerAction};

impl NativeLayerEngine {
    pub fn tick(&mut self) -> Result<NativeTickResult, String> {
        self.tick_filtered(|_| true)
    }

    pub fn tick_filtered(
        &mut self,
        filter_intent: impl FnMut(&TileTriggerIntent) -> bool,
    ) -> Result<NativeTickResult, String> {
        self.step_and_play(true, filter_intent)
    }

    /// A step whose world stands still, as it is paused or steps at another time: the scan line
    /// moves on over the tiles as they are, and without one only presses since the last step change
    /// any.
    pub fn tick_over_still_world(
        &mut self,
        filter_intent: impl FnMut(&TileTriggerIntent) -> bool,
    ) -> Result<NativeTickResult, String> {
        self.step_and_play(false, filter_intent)
    }

    /// Steps the behavior between two steps of the layer's scan line, which reads what it finds when
    /// it comes.
    pub fn move_world(&mut self) -> Result<(), String> {
        let behavior = self.behavior;
        let state = self.state.clone();
        self.state = self
            .random
            .scope(|| behavior.on_tick(state, &mut BehaviorContext::new()))?;
        Ok(())
    }

    /// A step of the layer that plays: the world `moves` first or stays as it is; then the scan line
    /// reads it, or without a line its changes play.
    fn step_and_play(
        &mut self,
        moves: bool,
        mut filter_intent: impl FnMut(&TileTriggerIntent) -> bool,
    ) -> Result<NativeTickResult, String> {
        let mut before = self.behavior.render_model(&self.state)?;
        let after = if moves {
            self.move_world()?;
            self.behavior.render_model(&self.state)?
        } else {
            before.trigger_types = None;
            before.clone()
        };

        let scanning = self.interpretation_profile.scans();
        // A new page's first lit column is a downbeat, not a Hold; the old page's Offs still go.
        let page = self.state.pages().map(|pages| pages.playing);
        let page_turned = page != std::mem::replace(&mut self.page_played, page) && scanning;
        let stable = page_turned
            || (scanning || self.behavior.reports_stable_tiles())
                && self.mapping_config.stable.action != TriggerAction::None;
        let next = to_snapshot(&after);
        let intents = if scanning {
            let profile = &self.interpretation_profile;
            let intents = interpret_scan_step(&self.scan_line, &next, self.tick, profile, stable);
            self.remember_scan_line(&next);
            intents
        } else {
            let previous = to_snapshot(&before);
            let intents =
                interpret_grid_step(&previous, &next, &self.interpretation_profile, stable);
            match self.unplayed_before.take() {
                Some(unplayed) => unplayed_presses::fold_unplayed_presses(
                    &unplayed,
                    &previous,
                    &next,
                    &self.interpretation_profile,
                    stable,
                    self.behavior.strikes_each_press(),
                    intents,
                ),
                None => intents,
            }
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
}
