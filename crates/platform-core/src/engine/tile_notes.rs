//! What a direct layer's notes did on each tile: the lit tiles a step struck, whose Off a live
//! key-up does not cover, and the note-ons its mapping played that no note-off has ended yet, so
//! a step plays no note-off for a tile whose note never played, and no layer plays the note-off
//! of an event at intensity 0 for a tile whose note is not sounding.

use crate::grid::{GRID_HEIGHT, GRID_WIDTH};
use crate::interpretation::TileTriggerIntent;
use crate::mapping::{
    map_intents_to_musical_events, target_for_kind, MappingConfig, MappingResult, TriggerAction,
};
use crate::{MusicalEvent, TileTriggerKind};

const TILE_COUNT: usize = GRID_WIDTH * GRID_HEIGHT;

pub(super) struct TileNotes {
    struck: [bool; TILE_COUNT],
    sounding: [u8; TILE_COUNT],
}

impl TileNotes {
    pub(super) fn new() -> Self {
        Self {
            struck: [false; TILE_COUNT],
            sounding: [0; TILE_COUNT],
        }
    }

    pub(super) fn struck(&self) -> &[bool] {
        &self.struck
    }

    /// Counts the notes `mapped` plays, in their order: a note-on adds one, except a Stable's,
    /// which keeps a held tile at one; a note-off ends one. With `pair`, or for the note-off
    /// `mapping` plays for a note-on at intensity 0, a note-off of a tile with no note sounding
    /// does not play.
    pub(super) fn note_played(
        &mut self,
        mapped: &mut MappingResult,
        mapping: &MappingConfig,
        pair: bool,
    ) {
        let events = std::mem::take(&mut mapped.events);
        let intents = std::mem::take(&mut mapped.event_intents);
        for (event, intent) in events.into_iter().zip(intents) {
            let silenced = intent.intensity == 0
                && target_for_kind(intent.kind, mapping).action == TriggerAction::NoteOn;
            let count = &mut self.sounding[index(&intent)];
            match event {
                MusicalEvent::NoteOn { .. } if intent.kind == TileTriggerKind::Stable => {
                    *count = (*count).max(1)
                }
                MusicalEvent::NoteOn { .. } => *count = count.saturating_add(1),
                MusicalEvent::NoteOff { .. } if (pair || silenced) && *count == 0 => continue,
                MusicalEvent::NoteOff { .. } => *count = count.saturating_sub(1),
                MusicalEvent::Cc { .. } => {}
            }
            mapped.events.push(event);
            mapped.event_intents.push(intent);
        }
    }

    /// Counts the notes `mapping` plays for `live_tiles`, which the runtime plays as they are,
    /// and keeps only those it plays: a press at intensity 0 on a tile with no note sounding has
    /// none to end.
    pub(super) fn note_live(
        &mut self,
        live_tiles: &mut Vec<TileTriggerIntent>,
        mapping: &MappingConfig,
    ) {
        live_tiles.retain(|tile| {
            let mut live = map_intents_to_musical_events(std::slice::from_ref(tile), mapping);
            let events = live.events.len();
            self.note_played(&mut live, mapping, false);
            live.events.len() == events
        });
    }

    /// Notes the tiles a direct step struck, which left the tiles `lit`.
    pub(super) fn note_strikes(&mut self, intents: &[TileTriggerIntent], lit: &[bool]) {
        for intent in intents {
            if intent.kind == TileTriggerKind::Activate {
                self.struck[index(intent)] = true;
            }
        }
        self.forget_dark(lit);
    }

    /// Forgets the strikes on tiles no longer `lit`.
    pub(super) fn forget_dark(&mut self, lit: &[bool]) {
        for (index, struck) in self.struck.iter_mut().enumerate() {
            *struck &= lit.get(index) == Some(&true);
        }
    }

    pub(super) fn forget_strikes(&mut self) {
        self.struck = [false; TILE_COUNT];
    }

    /// A layer turning to or from scan strikes no tiles, and any tile may still hold a note,
    /// which its next note-off ends.
    pub(super) fn start_scanning(&mut self) {
        self.forget_strikes();
        self.sounding = [1; TILE_COUNT];
    }
}

fn index(intent: &TileTriggerIntent) -> usize {
    intent.y * GRID_WIDTH + intent.x
}
