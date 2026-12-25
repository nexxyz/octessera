//! What a direct layer's notes did on each tile: the lit tiles a step struck, whose Off a live
//! key-up does not cover, and the note-ons its mapping played that no note-off has ended yet, so
//! a step plays no note-off for a tile whose note never played, and no layer plays the note-off
//! of an event at intensity 0 for a tile whose note is not sounding.

use crate::grid::{GRID_HEIGHT, GRID_WIDTH};
use crate::interpretation::TileTriggerIntent;
use crate::mapping::{target_for_kind, MappingConfig, MappingResult, TriggerAction};
use crate::{MusicalEvent, TileTriggerKind};

const TILE_COUNT: usize = GRID_WIDTH * GRID_HEIGHT;

pub(super) struct TileNotes {
    struck: [bool; TILE_COUNT],
    sounding: [u8; TILE_COUNT],
    /// The channel and note a scan last played each tile at.
    scanned: [Option<(u8, u8)>; TILE_COUNT],
}

impl TileNotes {
    pub(super) fn new() -> Self {
        Self {
            struck: [false; TILE_COUNT],
            sounding: [0; TILE_COUNT],
            scanned: [None; TILE_COUNT],
        }
    }

    pub(super) fn struck(&self) -> &[bool] {
        &self.struck
    }

    /// Counts the notes `mapped` plays, in their order: a note-on adds one, except a Stable's or
    /// one without `pair`, as a scan's, which keep a tile at one; a note-off ends one. With `pair`, or for the note-off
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
            let silenced = || target_for_kind(intent.kind, mapping).action == TriggerAction::NoteOn;
            let count = &mut self.sounding[index(&intent)];
            match event {
                MusicalEvent::NoteOn { .. } if !pair || intent.kind == TileTriggerKind::Stable => {
                    *count = (*count).max(1)
                }
                MusicalEvent::NoteOn { .. } => *count = count.saturating_add(1),
                MusicalEvent::NoteOff { .. } if *count == 0 && (pair || silenced()) => continue,
                MusicalEvent::NoteOff { .. } => *count = count.saturating_sub(1),
                MusicalEvent::Cc { .. } => {}
            }
            mapped.events.push(event);
            mapped.event_intents.push(intent);
        }
    }

    /// Counts the notes `live_tiles` play, a press On and a release Off whatever `mapping`'s own
    /// targets do, and keeps only the tiles the runtime has to play: a press at intensity 0 on a
    /// tile with no note sounding has none to end. On a layer that `scans` a press keeps a tile
    /// the scan plays at one, as its release ends the key they share.
    pub(super) fn note_live(
        &mut self,
        live_tiles: &mut Vec<TileTriggerIntent>,
        mapping: &MappingConfig,
        scans: bool,
    ) {
        live_tiles.retain(|tile| {
            let index = index(tile);
            let count = &mut self.sounding[index];
            let stamps = mapping.note_stamps.as_ref();
            if tile.kind != TileTriggerKind::Activate {
                // The release of a tile unstamped while it was down still ended its note.
                *count = count.saturating_sub(1);
            } else if stamps.is_some_and(|stamps| stamps.get(index).copied().flatten().is_none()) {
                return true;
            } else if mapping.intensity.level(tile.intensity) > 0 {
                *count = if scans { 1 } else { count.saturating_add(1) };
            } else if *count == 0 {
                return false;
            } else {
                *count -= 1;
            }
            true
        });
    }

    /// Counts the Offs of tiles unstamped since their note, which play no event as they name no
    /// pitch.
    pub(super) fn note_unstamped_offs(&mut self, offs: &[TileTriggerIntent]) {
        for intent in offs {
            let count = &mut self.sounding[index(intent)];
            *count = count.saturating_sub(1);
        }
    }

    /// Notes what a scan plays once its lanes settled which note each note-off ends: a note-off,
    /// which comes from another tile of the lane than the note, ends the note of every tile the
    /// scan played at its pitch.
    pub(super) fn note_scanned(
        &mut self,
        events: &[MusicalEvent],
        intents: &[Option<TileTriggerIntent>],
    ) {
        for (event, intent) in events.iter().zip(intents) {
            match (event, intent) {
                (MusicalEvent::NoteOn { channel, note, .. }, Some(intent)) => {
                    self.sounding[index(intent)] = 1;
                    self.scanned[index(intent)] = Some((*channel, *note));
                }
                (MusicalEvent::NoteOff { channel, note }, _) => {
                    for (key, count) in self.scanned.iter_mut().zip(&mut self.sounding) {
                        if *key == Some((*channel, *note)) {
                            (*key, *count) = (None, 0);
                        }
                    }
                }
                _ => {}
            }
        }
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

    /// A layer turning back from scan may still hold a note on any tile, which its next note-off
    /// ends.
    pub(super) fn stop_scanning(&mut self) {
        self.sounding = [1; TILE_COUNT];
    }
}

fn index(intent: &TileTriggerIntent) -> usize {
    intent.y * GRID_WIDTH + intent.x
}
