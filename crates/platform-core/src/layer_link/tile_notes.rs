//! What a layer's notes did on each tile: the lit tiles a direct step struck, whose Off a live
//! key-up does not cover, the step's note no note-off has ended yet, and the live press whose
//! release is still to come, so a step plays no note-off for a tile whose note never played, and
//! no layer plays the note-off of an event at intensity 0 for a tile whose note is not sounding.
//! A step's note and a press's end apart, since a press may play another instrument.

use crate::grid::{GRID_HEIGHT, GRID_WIDTH};
use crate::interpretation::{InterpretationProfile, TileTriggerIntent};
use crate::interpretation_scan::mapping_tile;
use crate::mapping::{target_for_kind, MappingConfig, MappingResult, TriggerAction};
use crate::{MusicalEvent, TileTriggerKind};

const TILE_COUNT: usize = GRID_WIDTH * GRID_HEIGHT;

pub(super) struct TileNotes {
    struck: [bool; TILE_COUNT],
    /// The channel of each tile's step's note no note-off has ended yet.
    sounding: [Option<u8>; TILE_COUNT],
    /// The tiles a live press has a note down on.
    pressed: [bool; TILE_COUNT],
    /// The channel and note a scan last played each tile at.
    scanned: [Option<(u8, u8)>; TILE_COUNT],
}

impl TileNotes {
    pub(super) fn new() -> Self {
        Self {
            struck: [false; TILE_COUNT],
            sounding: [None; TILE_COUNT],
            pressed: [false; TILE_COUNT],
            scanned: [None; TILE_COUNT],
        }
    }

    pub(super) fn struck(&self) -> &[bool] {
        &self.struck
    }

    /// Notes what a step's `mapped` plays, in its order. A tile holds one note however often it is
    /// struck, so one note-off ends it. With `pair`, or for the note-off `mapping` plays for a
    /// note-on at intensity 0, a note-off of a tile with no step's note sounding does not
    /// play: a press ends its own at its release.
    pub(super) fn note_played(
        &mut self,
        mapped: &mut MappingResult,
        mapping: &MappingConfig,
        pair: bool,
    ) {
        let events = std::mem::take(&mut mapped.events);
        let intents = std::mem::take(&mut mapped.event_intents);
        for (event, intent) in events.into_iter().zip(intents) {
            let index = index(&intent);
            let silenced = || target_for_kind(intent.kind, mapping).action == TriggerAction::NoteOn;
            match event {
                MusicalEvent::NoteOn { channel, .. } => self.sounding[index] = Some(channel),
                MusicalEvent::NoteOff { .. } => {
                    if self.sounding[index].take().is_none() && (pair || silenced()) {
                        continue;
                    }
                }
                MusicalEvent::Cc { .. } => {}
            }
            mapped.events.push(event);
            mapped.event_intents.push(intent);
        }
    }

    /// Notes what `live_tiles` play, a press On and a release Off whatever `mapping` plays for a
    /// step's Off, and keeps only the tiles the runtime has to play: a press at intensity 0 ends
    /// the tile's notes on the live channel, a finger's and a step's, and has none to end where
    /// none sounds there. On a layer that `scans` a press shares its key with the scan's note on
    /// that channel, so its release ends both. A step's note sounds on the tile whose mapping it
    /// played with, a press on its own tile.
    pub(super) fn note_live(
        &mut self,
        live_tiles: &mut Vec<TileTriggerIntent>,
        mapping: &MappingConfig,
        profile: &InterpretationProfile,
    ) {
        let scans = profile.scans();
        live_tiles.retain(|tile| {
            let index = index(tile);
            let (x, y) = mapping_tile(GRID_WIDTH, GRID_HEIGHT, tile.x, tile.y, &profile.state.tick);
            let mapped = y * GRID_WIDTH + x;
            let stamps = mapping.note_stamps.as_ref();
            let shared =
                self.sounding[mapped].is_some() && self.sounding[mapped] == mapping.live_channel();
            if tile.kind != TileTriggerKind::Activate {
                // The release of a tile unstamped while it was down still ended its note.
                if std::mem::take(&mut self.pressed[index]) && scans && shared {
                    self.sounding[mapped] = None;
                }
            } else if stamps.is_some_and(|stamps| stamps.get(mapped).copied().flatten().is_none()) {
                return true;
            } else if mapping.intensity.level(tile.intensity) > 0 {
                self.pressed[index] = true;
            } else {
                if shared {
                    self.sounding[mapped] = None;
                }
                return std::mem::take(&mut self.pressed[index]) || shared;
            }
            true
        });
    }

    /// Notes the Offs of tiles unstamped since their note, which play no event as they name no
    /// pitch.
    pub(super) fn note_unstamped_offs(&mut self, offs: &[TileTriggerIntent]) {
        for intent in offs {
            self.sounding[index(intent)] = None;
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
                    self.sounding[index(intent)] = Some(*channel);
                    self.scanned[index(intent)] = Some((*channel, *note));
                }
                (MusicalEvent::NoteOff { channel, note }, _) => {
                    for (key, sounding) in self.scanned.iter_mut().zip(&mut self.sounding) {
                        if *key == Some((*channel, *note)) {
                            (*key, *sounding) = (None, None);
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

    /// A drain ended every step's note the tiles had sounding; a press it keeps is still down.
    pub(super) fn forget_notes(&mut self) {
        self.sounding = [None; TILE_COUNT];
    }
}

fn index(intent: &TileTriggerIntent) -> usize {
    intent.y * GRID_WIDTH + intent.x
}
