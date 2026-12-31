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

/// The tiles whose note is sounding, for a behavior that lights tiles without playing them: it
/// sends an Off only for a tile that played and no second On while one still sounds. Not saved,
/// so a loaded world starts with nothing sounding.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PlayedTiles {
    sounding: u64,
    /// The lit tiles before the first input since the last step, whose changes the step plays.
    lit_before_input: Option<u64>,
}

impl PlayedTiles {
    /// Every tile's note sounding, as if each had played.
    #[cfg(test)]
    pub(crate) fn all_sounding() -> Self {
        Self {
            sounding: u64::MAX,
            lit_before_input: None,
        }
    }

    #[cfg(test)]
    pub(crate) fn sounds(&self, index: usize) -> bool {
        self.sounding & 1u64 << index != 0
    }

    /// Remembers the lit tiles before an input, unless an earlier input since the step did.
    pub(crate) fn note_input(&mut self, lit_before: &[bool]) {
        self.lit_before_input.get_or_insert(lit_mask(lit_before));
    }

    /// The next step no longer plays what the inputs since the last one changed, up to the tiles
    /// `lit` now: the layer `played` it, or dropped it.
    pub(crate) fn settle_inputs(&mut self, lit: &[bool], played: bool) {
        if let Some(before) = self.lit_before_input.take() {
            let lit = lit_mask(lit);
            self.sounding &= lit | !before;
            if played {
                self.sounding |= lit & !before;
            }
        }
    }

    /// Pairs a step's `triggers`, which led from the lit tiles `start` to `next`. A tile an input
    /// changed since the step before plays its change from before that input, as the engine
    /// plays it; on any other tile an Activate of a sounding tile turns Stable and a Deactivate
    /// of a silent one turns None.
    pub(crate) fn pair(&mut self, triggers: &mut [TileTriggerType], start: &[bool], next: &[bool]) {
        let before_input = self.lit_before_input.take();
        for (index, trigger) in triggers.iter_mut().enumerate() {
            let bit = 1u64 << index;
            let sounding = self.sounding & bit != 0;
            match before_input.map(|lit| lit & bit != 0) {
                Some(was) if was != start[index] => match (was, next[index]) {
                    (false, true) => self.sounding |= bit,
                    (true, false) => self.sounding &= !bit,
                    _ => {}
                },
                _ => match *trigger {
                    TileTriggerType::Activate if sounding => *trigger = TileTriggerType::Stable,
                    TileTriggerType::Activate => self.sounding |= bit,
                    TileTriggerType::Deactivate if !sounding => *trigger = TileTriggerType::None,
                    TileTriggerType::Deactivate => self.sounding &= !bit,
                    _ => {}
                },
            }
        }
    }
}

fn lit_mask(lit: &[bool]) -> u64 {
    lit.iter()
        .enumerate()
        .filter(|(_, lit)| **lit)
        .fold(0, |mask, (index, _)| mask | 1u64 << index)
}

/// Marks the tiles a behavior forced this step, such as a touched or spawned tile, as activating.
pub(crate) fn activate_tiles(triggers: &mut [TileTriggerType], tiles: &[usize]) {
    for index in tiles {
        triggers[*index] = TileTriggerType::Activate;
    }
}
