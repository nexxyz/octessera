//! What a layer's step plays: the scan line reads the tiles, or without one the behavior's own
//! events play.

use super::LayerLink;
use crate::behavior::BehaviorRenderModel;
use crate::grid::{GRID_HEIGHT, GRID_WIDTH};
use crate::interpretation::{interpret_scan_step, GridSnapshot, TileTriggerIntent};
use crate::interpretation_scan::compute_degree;
use crate::layer_tiles::{StandingTiles, TileEvent};
use crate::mapping::{map_intents_to_musical_events, TriggerAction};
use crate::{NativeTickResult, TileTriggerKind};

impl LayerLink {
    /// Plays the tiles as they stand `now`, by the scan line or else by the behavior's `events`; see
    /// `NativeLayerEngine::play_step`.
    pub(crate) fn play_step(
        &mut self,
        now: StandingTiles,
        events: Vec<TileEvent>,
        mut filter_intent: impl FnMut(&TileTriggerIntent) -> bool,
    ) -> NativeTickResult {
        let after = now.model;
        let scanning = self.scans();
        // A new page's first lit column is a downbeat, not a Hold; the old page's Offs still go.
        let page_turned =
            now.page != std::mem::replace(&mut self.page_played, now.page) && scanning;
        let stable = page_turned || self.mapping_config.stable.action != TriggerAction::None;
        let intents = if scanning {
            self.read_scan_line(&after, stable)
        } else {
            self.read_events(events, stable)
        };
        // From here on a tile plays as the one whose mapping it has, at its own intensity.
        let intents = intents
            .into_iter()
            .map(|mut intent| {
                if page_turned && intent.kind == TileTriggerKind::Stable {
                    intent.kind = TileTriggerKind::Activate;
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

    fn read_scan_line(
        &mut self,
        now: &BehaviorRenderModel,
        stable: bool,
    ) -> Vec<TileTriggerIntent> {
        let next = GridSnapshot {
            width: GRID_WIDTH,
            height: GRID_HEIGHT,
            tiles: now.tiles.clone(),
        };
        let profile = &self.interpretation_profile;
        let intents = interpret_scan_step(&self.scan_line, &next, self.tick, profile, stable);
        self.remember_scan_line(&next);
        intents
    }

    fn read_events(&self, events: Vec<TileEvent>, stable: bool) -> Vec<TileTriggerIntent> {
        let profile = &self.interpretation_profile;
        events
            .into_iter()
            .filter(|(_, kind)| stable || *kind != TileTriggerKind::Stable)
            .map(|(tile, kind)| {
                let (x, y) = (tile % GRID_WIDTH, tile / GRID_WIDTH);
                TileTriggerIntent {
                    x,
                    y,
                    kind,
                    degree: compute_degree(GRID_WIDTH, GRID_HEIGHT, x, y, profile),
                    intensity: crate::DEFAULT_TILE_INTENSITY,
                }
            })
            .collect()
    }
}
