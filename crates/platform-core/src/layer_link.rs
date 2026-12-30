//! A layer's Link: how the tiles Build gives out are read and mapped to notes. It gets them as
//! `layer_tiles`, never the world or the behavior they come from.

use crate::behavior::BehaviorRenderModel;
use crate::grid::{GRID_HEIGHT, GRID_WIDTH};
use crate::interpretation::{InterpretationProfile, TileTriggerIntent};
use crate::interpretation_scan::{compute_degree, mapping_tile};
use crate::layer_tiles::{InputTiles, TileChange};
use crate::mapping::{
    map_intents_to_musical_events, nearest_tile_for_note, plays_tile, MappingConfig,
};
use crate::{MusicalEvent, NativeInputResult, TileTriggerKind, WaitingOffs};
use scan_line::SCAN_LINE_LEN;
use tile_notes::TileNotes;

pub(crate) struct LayerLink {
    interpretation_profile: InterpretationProfile,
    mapping_config: MappingConfig,
    tick: usize,
    /// The tiles under the scan line at its last step, one per line position.
    scan_line: [bool; SCAN_LINE_LEN],
    /// The tiles before the first input since the last step that changed some it did not play
    /// live, so the next step plays what they changed.
    unplayed_before: Option<Vec<bool>>,
    /// Whether the scan line turned round and reads the line it played last again at its next step.
    reads_again: bool,
    tile_notes: TileNotes,
}

impl LayerLink {
    pub(crate) fn new(
        interpretation_profile: InterpretationProfile,
        mapping_config: MappingConfig,
    ) -> Self {
        Self {
            interpretation_profile,
            mapping_config,
            tick: 0,
            scan_line: [false; SCAN_LINE_LEN],
            unplayed_before: None,
            reads_again: false,
            tile_notes: TileNotes::new(),
        }
    }

    /// Whether a scan line, not the behavior's own events, plays the layer.
    pub(crate) fn scans(&self) -> bool {
        self.interpretation_profile.scans()
    }

    /// The tiles as Link last played them, where inputs changed some the step to come has to play.
    pub(crate) fn take_unplayed(&mut self) -> Option<Vec<bool>> {
        self.unplayed_before.take()
    }

    pub(crate) fn interpretation_profile(&self) -> &InterpretationProfile {
        &self.interpretation_profile
    }

    /// A layer that scans strikes no tiles and plays presses with its line, so it forgets the
    /// tiles its direct steps struck and the presses they had still to play, while it keeps
    /// counting the notes each tile has sounding; turning back from scan, which drains it, it
    /// counts none.
    pub(crate) fn set_interpretation_profile(
        &mut self,
        interpretation_profile: InterpretationProfile,
    ) {
        if interpretation_profile.scans() {
            self.tile_notes.forget_strikes();
            self.unplayed_before = None;
        } else if self.interpretation_profile.scans() {
            self.tile_notes.forget_notes();
        }
        self.interpretation_profile = interpretation_profile;
    }

    pub(crate) fn mapping_config(&self) -> &MappingConfig {
        &self.mapping_config
    }

    pub(crate) fn set_mapping_config(&mut self, mapping_config: MappingConfig) {
        self.mapping_config = mapping_config;
    }

    pub(crate) fn with_mapping_tile(&self, mut intent: TileTriggerIntent) -> TileTriggerIntent {
        (intent.x, intent.y) = mapping_tile(
            GRID_WIDTH,
            GRID_HEIGHT,
            intent.x,
            intent.y,
            &self.interpretation_profile.state.tick,
        );
        intent
    }

    pub(crate) fn mapping_tile_index(&self, index: usize) -> usize {
        let (x, y) = (index % GRID_WIDTH, index / GRID_WIDTH);
        let strategy = &self.interpretation_profile.state.tick;
        let (x, y) = mapping_tile(GRID_WIDTH, GRID_HEIGHT, x, y, strategy);
        y * GRID_WIDTH + x
    }

    pub(crate) fn tile_for_note(&self, note: u8) -> Option<usize> {
        nearest_tile_for_note(&self.interpretation_profile, &self.mapping_config, note)
            .map(|(tile, _)| tile)
    }

    pub(crate) fn plays_tile(&self, index: usize) -> bool {
        plays_tile(&self.interpretation_profile, &self.mapping_config, index)
    }

    pub(crate) fn note_scanned_events(
        &mut self,
        events: &[MusicalEvent],
        intents: &[Option<TileTriggerIntent>],
    ) {
        self.tile_notes.note_scanned(events, intents);
    }

    pub(crate) fn has_unplayed_presses(&self) -> bool {
        self.unplayed_before.is_some()
    }

    /// Plays at once what the behavior plays live and, with Note Preview on, the tile pressed or let
    /// go that it does not play itself, at the press's intensity where it has one; the other changes
    /// wait for the next step.
    pub(crate) fn play_input(&mut self, input: InputTiles) -> NativeInputResult {
        let InputTiles {
            change,
            live,
            ended,
            left_unplayed,
            press_intensity,
        } = input;
        let mut live_tiles = self.live_tile_intents(&live, &change.after);
        if self.interpretation_profile.event.enabled {
            let mut previewed = self.live_tile_intents(left_unplayed.as_slice(), &change.after);
            for tile in &mut previewed {
                tile.intensity = press_intensity.unwrap_or(tile.intensity);
            }
            live_tiles.append(&mut previewed);
        }
        let ended: Vec<_> = ended.into_iter().map(|(x, y)| (x, y, false)).collect();
        let ended = self.live_tile_intents(&ended, &change.after);
        let (live_tiles, waiting_offs) = self.play_change(&change, live_tiles, &ended);
        NativeInputResult {
            live_tiles,
            waiting_offs,
            model: change.after,
        }
    }

    /// Plays the `live_tiles` of a `change`, leaving out a press at intensity 0
    /// with no note to end; see `TileNotes::note_live`. On a layer that does not scan it also
    /// remembers what the step has still to play; see `unplayed_presses::remember_unplayed`. Also
    /// returns the Offs still waiting on the `ended` tiles, which play at once; any other tile, such
    /// as a toggled one, keeps its Off waiting.
    pub(crate) fn play_change(
        &mut self,
        change: &TileChange,
        mut live_tiles: Vec<TileTriggerIntent>,
        ended: &[TileTriggerIntent],
    ) -> (Vec<TileTriggerIntent>, WaitingOffs) {
        // A press at intensity 0 has played live even where the count keeps it from the
        // runtime, so no later step plays it again. While Tile On plays no note a press is
        // silent and leaves its tile to the step.
        let pressed = match self.mapping_config.live_channel() {
            Some(_) => live_tiles.clone(),
            None => Vec::new(),
        };
        let scans = self.interpretation_profile.scans();
        self.tile_notes.note_live(
            &mut live_tiles,
            &self.mapping_config,
            &self.interpretation_profile,
        );
        if scans {
            return (live_tiles, Vec::new());
        }
        let (unplayed, offs) = unplayed_presses::remember_unplayed(
            self.unplayed_before.take(),
            &change.before.tiles,
            &change.after.tiles,
            &pressed,
            ended,
            self.tile_notes.struck(),
        );
        self.unplayed_before = unplayed;
        self.tile_notes.forget_dark(&change.after.tiles);
        let mut offs = map_intents_to_musical_events(&offs, &self.mapping_config);
        self.tile_notes
            .note_played(&mut offs, &self.mapping_config, false);
        let waiting_offs = offs
            .events
            .into_iter()
            .zip(offs.event_intents.into_iter().map(Some))
            .collect();
        (live_tiles, waiting_offs)
    }

    /// The `live` tiles, as (x, y, down), as intents at their intensity in `model`: a key down
    /// `Activate`, up `Deactivate`.
    pub(crate) fn live_tile_intents(
        &self,
        live: &[(usize, usize, bool)],
        model: &BehaviorRenderModel,
    ) -> Vec<TileTriggerIntent> {
        live.iter()
            .filter(|(x, y, _)| *x < GRID_WIDTH && *y < GRID_HEIGHT)
            .map(|&(x, y, down)| TileTriggerIntent {
                x,
                y,
                kind: if down {
                    TileTriggerKind::Activate
                } else {
                    TileTriggerKind::Deactivate
                },
                degree: compute_degree(GRID_WIDTH, GRID_HEIGHT, x, y, &self.interpretation_profile),
                intensity: model.tile_intensity(x, y),
            })
            .collect()
    }
}

mod scan_line;
mod steps;
mod tile_notes;
mod unplayed_presses;
