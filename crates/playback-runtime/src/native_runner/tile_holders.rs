//! Who holds each layer's tiles down: the fingers whose press the layer's engine took, until they let
//! go, so a release reaches that layer whichever layer or page has the grid by then.

use super::{GRID_HEIGHT, GRID_WIDTH, LAYER_COUNT};

const TILE_COUNT: usize = GRID_WIDTH * GRID_HEIGHT;

/// Per layer, whether a finger holds each tile, by tile index.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct TileHolders {
    fingers: [[bool; TILE_COUNT]; LAYER_COUNT],
}

impl Default for TileHolders {
    fn default() -> Self {
        Self {
            fingers: [[false; TILE_COUNT]; LAYER_COUNT],
        }
    }
}

impl TileHolders {
    /// A finger's press of `tile` went to `layer`.
    pub(super) fn finger_down(&mut self, layer: usize, tile: usize) {
        self.fingers[layer][tile] = true;
    }

    /// The finger on `tile` lets go: the layers that held it and let it up now.
    pub(super) fn finger_up(&mut self, tile: usize) -> Vec<usize> {
        let mut layers = Vec::new();
        for (layer, fingers) in self.fingers.iter_mut().enumerate() {
            if std::mem::take(&mut fingers[tile]) {
                layers.push(layer);
            }
        }
        layers
    }

    /// The tiles some finger holds on any layer, by tile index.
    pub(super) fn finger_tiles(&self) -> impl Iterator<Item = usize> + '_ {
        (0..TILE_COUNT).filter(|tile| self.fingers.iter().any(|fingers| fingers[*tile]))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_finger_lets_go_on_every_layer_that_took_its_press_and_once() {
        let mut holders = TileHolders::default();
        for (layer, tile) in [(0, 0), (7, 63), (2, 63), (2, 5)] {
            holders.finger_down(layer, tile);
        }
        assert_eq!(holders.finger_tiles().collect::<Vec<_>>(), [0, 5, 63]);
        assert_eq!(holders.finger_up(63), [2, 7]);
        assert!(holders.finger_up(63).is_empty());
        assert!(holders.finger_up(1).is_empty());
        assert_eq!(holders.finger_tiles().collect::<Vec<_>>(), [0, 5]);
        assert_eq!(holders.finger_up(0), [0]);
        assert_eq!(holders.finger_up(5), [2]);
        assert_eq!(holders, TileHolders::default());
    }
}
