//! A layer's Link: how the tiles Build gives out are read and mapped to notes. It gets them as
//! `layer_tiles`, never the world or the behavior they come from.

use crate::behavior::BehaviorRenderModel;
use crate::grid::{GRID_HEIGHT, GRID_WIDTH};
use crate::interpretation::{GridSnapshot, InterpretationProfile, TileTriggerIntent};
use crate::interpretation_scan::{compute_degree, mapping_tile};
use crate::layer_tiles::{InputTiles, TileChange};
use crate::mapping::{activate_tile_for_note, map_intents_to_musical_events, MappingConfig};
use crate::{MusicalEvent, NativeInputResult, TileTriggerKind, WaitingOffs};
use scan_line::SCAN_LINE_LEN;
use tile_notes::TileNotes;

pub(crate) use scan_line::same_step;

pub(crate) struct LayerLink {
    interpretation_profile: InterpretationProfile,
    mapping_config: MappingConfig,
    tick: usize,
    /// The tiles under the scan line at its last step, one per line position.
    scan_line: [bool; SCAN_LINE_LEN],
    /// The grid before the first input since the last step that changed tiles it did not play
    /// live, so the next step plays what they changed.
    unplayed_before: Option<GridSnapshot>,
    /// Whether the scan line turned round and reads the line it played last again at its next step.
    reads_again: bool,
    tile_notes: TileNotes,
    /// The page the last step played, of a behavior that has pages.
    page_played: Option<(usize, usize)>,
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
            page_played: None,
        }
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
        activate_tile_for_note(&self.interpretation_profile, &self.mapping_config, note)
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

    /// Plays at once what the behavior plays live and, with Note Preview on, the tile it leaves to
    /// that; the other changes wait for the next step.
    pub(crate) fn play_input(&mut self, input: InputTiles) -> NativeInputResult {
        let InputTiles {
            change,
            mut live,
            preview,
        } = input;
        live.extend(preview.filter(|_| self.interpretation_profile.event.enabled));
        let (live_tiles, waiting_offs) = self.play_change(&change, &live);
        NativeInputResult {
            live_tiles,
            waiting_offs,
            model: change.after,
        }
    }

    /// Plays the `live` tiles of a `change`, as (x, y, down), as far as the tile-note count plays
    /// them, on every layer, and on one that does not scan remembers what the step has still to
    /// play; see `unplayed_presses::remember_unplayed`. On a behavior that strikes each press,
    /// whose keys hold their tiles as long as they are down, also returns the Offs still waiting
    /// on tiles a live key went down on, which its key ends at once; a toggled tile keeps its Off
    /// waiting.
    pub(crate) fn play_change(
        &mut self,
        change: &TileChange,
        live: &[(usize, usize, bool)],
    ) -> (Vec<TileTriggerIntent>, WaitingOffs) {
        let mut live_tiles = self.live_tile_intents(live, &change.after);
        // A press at intensity 0 has played live even where the count keeps it from the
        // runtime, so no later step plays it again.
        let pressed = live_tiles.clone();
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
            &to_snapshot(&change.before),
            &to_snapshot(&change.after),
            &pressed,
            self.tile_notes.struck(),
        );
        self.unplayed_before = unplayed;
        self.tile_notes.forget_dark(&change.after.tiles);
        if !change.strikes_each_press {
            return (live_tiles, Vec::new());
        }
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

    /// The `live` tiles as intents at their intensity in `model`: a key down `Activate`, up
    /// `Deactivate`.
    fn live_tile_intents(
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

fn to_snapshot(model: &BehaviorRenderModel) -> GridSnapshot {
    GridSnapshot {
        width: GRID_WIDTH,
        height: GRID_HEIGHT,
        tiles: model.tiles.clone(),
        trigger_types: model.trigger_types.clone(),
    }
}

mod scan_line;
mod steps;
mod tile_notes;
mod unplayed_presses;
