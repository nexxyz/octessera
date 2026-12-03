use crate::behavior::TileTriggerType;
use crate::grid::{GRID_HEIGHT, GRID_WIDTH};

pub(crate) const TILE_COUNT: usize = GRID_WIDTH * GRID_HEIGHT;

pub(crate) fn trigger_types_from_tiles(previous: &[bool], next: &[bool]) -> Vec<TileTriggerType> {
    lit_trigger_types(previous, next, |lit| lit)
}

/// Each tile's trigger from whether `lit` held for it before and holds now: newly lit activates,
/// newly dark deactivates, still lit is stable.
pub(crate) fn lit_trigger_types<T: Copy>(
    previous: &[T],
    next: &[T],
    lit: impl Fn(T) -> bool,
) -> Vec<TileTriggerType> {
    (0..TILE_COUNT)
        .map(|index| match (lit(previous[index]), lit(next[index])) {
            (false, true) => TileTriggerType::Activate,
            (true, false) => TileTriggerType::Deactivate,
            (true, true) => TileTriggerType::Stable,
            (false, false) => TileTriggerType::None,
        })
        .collect()
}

/// Each tile's trigger from a level that shows from `visible` up but activates only on crossing
/// `activate`: a tile that rises past `activate` activates, one that falls below `visible`
/// deactivates, and one still at or above `visible` is stable.
pub(crate) fn level_trigger_types(
    previous: &[u8],
    next: &[u8],
    visible: u8,
    activate: u8,
) -> Vec<TileTriggerType> {
    (0..TILE_COUNT)
        .map(|index| {
            if previous[index] < activate && next[index] >= activate {
                TileTriggerType::Activate
            } else if previous[index] >= visible && next[index] < visible {
                TileTriggerType::Deactivate
            } else if next[index] >= visible {
                TileTriggerType::Stable
            } else {
                TileTriggerType::None
            }
        })
        .collect()
}

/// Marks the tiles a behavior forced this step, such as a touched or spawned tile, as activating.
pub(crate) fn activate_tiles(triggers: &mut [TileTriggerType], tiles: &[usize]) {
    for index in tiles {
        triggers[*index] = TileTriggerType::Activate;
    }
}
