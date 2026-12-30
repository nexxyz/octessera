//! Who holds each layer's tiles down: the fingers whose press the layer's engine took, the keys of
//! a MIDI keyboard on the layer's channel, and that keyboard's sustain pedal, which keeps down each
//! tile the last of them lets go of while it is down. A tile's release goes to the layer its press
//! went to, whichever layer or page has the grid by then, and once: when nothing holds it any more.

use super::{GRID_HEIGHT, GRID_WIDTH, LAYER_COUNT};

const TILE_COUNT: usize = GRID_WIDTH * GRID_HEIGHT;
const NOTE_COUNT: usize = 128;

/// Tiles of one layer, by index.
pub(super) type TileSet = [bool; TILE_COUNT];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct TileHolders([LayerHolders; LAYER_COUNT]);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct LayerHolders {
    fingers: TileSet,
    /// The tile each key of the keyboard down holds, by note.
    keys: [Option<u8>; NOTE_COUNT],
    pedal: bool,
    /// The tiles only the pedal still holds.
    sustained: TileSet,
}

impl Default for TileHolders {
    fn default() -> Self {
        Self([LayerHolders::NONE; LAYER_COUNT])
    }
}

impl LayerHolders {
    const NONE: Self = Self {
        fingers: [false; TILE_COUNT],
        keys: [None; NOTE_COUNT],
        pedal: false,
        sustained: [false; TILE_COUNT],
    };

    fn holds(&self, tile: usize) -> bool {
        self.fingers[tile] || self.keys.contains(&Some(tile as u8))
    }

    /// One holder of `tile` is gone; true when that lets the tile go.
    fn lose_holder(&mut self, tile: usize) -> bool {
        if self.holds(tile) {
            return false;
        }
        self.sustained[tile] = self.pedal;
        !self.pedal
    }
}

impl TileHolders {
    /// A finger's press of `tile` went to `layer`.
    pub(super) fn finger_down(&mut self, layer: usize, tile: usize) {
        let holders = &mut self.0[layer];
        holders.fingers[tile] = true;
        holders.sustained[tile] = false;
    }

    /// The finger on `tile` lets go; true when `layer` took its press and nothing holds the tile
    /// there any more.
    pub(super) fn finger_up(&mut self, layer: usize, tile: usize) -> bool {
        let holders = &mut self.0[layer];
        std::mem::take(&mut holders.fingers[tile]) && holders.lose_holder(tile)
    }

    /// Whether a finger holds any tile, on any layer.
    pub(super) fn any_finger(&self) -> bool {
        self.0.iter().any(|holders| holders.fingers.contains(&true))
    }

    /// The key `note` of `layer`'s keyboard goes down on `tile`, or with None comes up. Returns the
    /// tile it held before, when that lets it go.
    pub(super) fn key(&mut self, layer: usize, note: u8, tile: Option<usize>) -> Option<usize> {
        let holders = &mut self.0[layer];
        let held = holders.keys.get_mut(usize::from(note))?;
        let left = std::mem::replace(held, tile.map(|tile| tile as u8));
        if let Some(tile) = tile {
            holders.sustained[tile] = false;
        }
        left.map(usize::from)
            .filter(|left| Some(*left) != tile && holders.lose_holder(*left))
    }

    pub(super) fn pedal_down(&mut self, layer: usize) {
        self.0[layer].pedal = true;
    }

    /// The pedal of `layer`'s keyboard comes up: the tiles that lets go.
    pub(super) fn pedal_up(&mut self, layer: usize) -> TileSet {
        let holders = &mut self.0[layer];
        holders.pedal = false;
        std::mem::replace(&mut holders.sustained, LayerHolders::NONE.sustained)
    }

    /// `layer`'s keyboard lets go of everything, its keys and its pedal: the tiles that lets go.
    pub(super) fn keyboard_up(&mut self, layer: usize) -> TileSet {
        let mut left = self.pedal_up(layer);
        let holders = &mut self.0[layer];
        for tile in std::mem::replace(&mut holders.keys, LayerHolders::NONE.keys) {
            if let Some(tile) = tile.map(usize::from) {
                left[tile] = !holders.fingers[tile];
            }
        }
        left
    }

    /// Everything lets go of `layer`: the tiles something held there.
    pub(super) fn all_up(&mut self, layer: usize) -> TileSet {
        let mut left = self.keyboard_up(layer);
        for (left, finger) in left.iter_mut().zip(&mut self.0[layer].fingers) {
            *left |= std::mem::take(finger);
        }
        left
    }

    /// Whether anything holds `tile` of `layer`.
    #[cfg(test)]
    pub(super) fn holds(&self, layer: usize, tile: usize) -> bool {
        self.0[layer].holds(tile) || self.0[layer].sustained[tile]
    }

    /// The keys of `layer`'s keyboard down, as (note, tile).
    #[cfg(test)]
    pub(super) fn keys_down(&self, layer: usize) -> impl Iterator<Item = (u8, usize)> + '_ {
        let keys = self.0[layer].keys.iter().enumerate();
        keys.filter_map(|(note, tile)| Some((note as u8, usize::from((*tile)?))))
    }
}

#[cfg(test)]
mod tests;
