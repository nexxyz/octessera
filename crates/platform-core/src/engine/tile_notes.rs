//! What a direct layer's notes did on each tile: the lit tiles a step struck, whose Off a live
//! key-up does not cover, and the Ons and Stables no Off has ended yet, so a step plays no Off
//! for a tile whose note never played.

use crate::grid::{GRID_HEIGHT, GRID_WIDTH};
use crate::interpretation::TileTriggerIntent;
use crate::TileTriggerKind;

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

    /// Counts the Ons, Stables and Offs a step or a live key played.
    pub(super) fn note_played(&mut self, intents: &[TileTriggerIntent]) {
        for intent in intents {
            let count = &mut self.sounding[index(intent)];
            *count = match intent.kind {
                TileTriggerKind::Activate | TileTriggerKind::Stable => count.saturating_add(1),
                TileTriggerKind::Deactivate => count.saturating_sub(1),
            };
        }
    }

    /// Notes what a direct step played, which left the tiles `lit`.
    pub(super) fn note_step(&mut self, intents: &[TileTriggerIntent], lit: &[bool]) {
        for intent in intents {
            if intent.kind == TileTriggerKind::Activate {
                self.struck[index(intent)] = true;
            }
        }
        self.forget_dark(lit);
        self.note_played(intents);
    }

    /// Forgets the strikes on tiles no longer `lit`.
    pub(super) fn forget_dark(&mut self, lit: &[bool]) {
        for (index, struck) in self.struck.iter_mut().enumerate() {
            *struck &= lit.get(index) == Some(&true);
        }
    }

    /// Whether a step plays `intent`: every intent but the Off of a tile with no note sounding.
    pub(super) fn plays(&self, intent: &TileTriggerIntent) -> bool {
        intent.kind != TileTriggerKind::Deactivate || self.sounding[index(intent)] > 0
    }

    pub(super) fn forget_strikes(&mut self) {
        self.struck = [false; TILE_COUNT];
    }

    /// A layer turning to scan strikes no tiles, and any tile may still sound when it turns back.
    pub(super) fn start_scanning(&mut self) {
        self.forget_strikes();
        self.sounding = [u8::MAX; TILE_COUNT];
    }
}

fn index(intent: &TileTriggerIntent) -> usize {
    intent.y * GRID_WIDTH + intent.x
}
