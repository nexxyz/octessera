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
/// deactivates, and one still at or above `visible` is stable. A `forced` tile, such as a touched
/// or spawned one, activates whenever it shows.
pub(crate) fn level_trigger_types(
    previous: &[u8],
    next: &[u8],
    visible: u8,
    activate: u8,
    forced: &[usize],
) -> Vec<TileTriggerType> {
    let mut triggers = (0..TILE_COUNT)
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
        .collect::<Vec<_>>();
    for index in forced.iter().filter(|index| next[**index] >= visible) {
        triggers[*index] = TileTriggerType::Activate;
    }
    triggers
}

/// The tiles a behavior said Tile On of and no Tile Off since, for one that also lights tiles
/// without an On: it says Tile Off only of these and no second On of one. Not saved, so a loaded
/// world has said nothing yet.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PlayedTiles(u64);

impl PlayedTiles {
    /// Every tile on.
    #[cfg(test)]
    pub(crate) fn all_on() -> Self {
        Self(u64::MAX)
    }

    #[cfg(test)]
    pub(crate) fn is_on(&self, index: usize) -> bool {
        self.0 & 1u64 << index != 0
    }

    /// Pairs a step's `triggers`, which led from the lit tiles `start` to `next`. A tile inputs
    /// changed since `before_inputs` keeps its trigger, as its change from there is what counts: one
    /// lit throughout stays on or not. It counts on Link to join that change with the step's event, so
    /// where Link drops the change, on a Scan switch, `before_inputs` must be forgotten too. Otherwise
    /// a tile an input darkened and this step lights again could strike while it counts as not on: its
    /// Tile Off would never be said and its note would hang. On any other tile an Activate of one that
    /// is on turns Stable and a Deactivate of one that is not turns None.
    pub(crate) fn pair(
        &mut self,
        triggers: &mut [TileTriggerType],
        before_inputs: Option<&[bool]>,
        start: &[bool],
        next: &[bool],
    ) {
        let before = before_inputs.unwrap_or(start);
        for (index, trigger) in triggers.iter_mut().enumerate() {
            let bit = 1u64 << index;
            let was_on = before[index] && self.0 & bit != 0;
            let on = if before[index] != start[index] {
                next[index] && (was_on || !before[index])
            } else {
                match *trigger {
                    TileTriggerType::Activate => {
                        if was_on {
                            *trigger = TileTriggerType::Stable;
                        }
                        true
                    }
                    TileTriggerType::Deactivate => {
                        if !was_on {
                            *trigger = TileTriggerType::None;
                        }
                        false
                    }
                    _ => was_on,
                }
            };
            self.0 = if on { self.0 | bit } else { self.0 & !bit };
        }
    }
}

/// Marks the tiles a behavior forced this step, such as a touched or spawned tile, as activating.
pub(crate) fn activate_tiles(triggers: &mut [TileTriggerType], tiles: &[usize]) {
    for index in tiles {
        triggers[*index] = TileTriggerType::Activate;
    }
}
