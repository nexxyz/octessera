//! How a behavior's own strengths (a speed, a height, an amount) become its tiles' intensities.
use super::grid_transitions::TILE_COUNT;
use crate::DEFAULT_TILE_INTENSITY;

/// What the weakest tile plays at: soft, but never the silence of 0.
const SOFTEST: f32 = 45.0;
const LOUDEST: f32 = 127.0;

/// Every tile at the intensity a behavior without strengths plays at.
pub(crate) fn default_intensities() -> [u8; TILE_COUNT] {
    [DEFAULT_TILE_INTENSITY; TILE_COUNT]
}

/// The intensity of `strength`: the softest at 0, rising evenly to the loudest at `full` and
/// staying there above it.
pub(crate) fn strength_intensity(strength: f32, full: f32) -> u8 {
    let share = (strength / full).clamp(0.0, 1.0);
    (SOFTEST + share * (LOUDEST - SOFTEST) + 0.5) as u8
}

/// The tiles whose level reaches `visible`, and each one's intensity by its level, the loudest
/// at `full`.
pub(crate) fn lit_levels(
    levels: impl Iterator<Item = u8>,
    visible: u8,
    full: u8,
) -> (Vec<bool>, [u8; TILE_COUNT]) {
    let mut intensities = default_intensities();
    let tiles = levels
        .zip(&mut intensities)
        .map(|(level, intensity)| {
            let lit = level >= visible;
            if lit {
                *intensity = strength_intensity(f32::from(level), f32::from(full));
            }
            lit
        })
        .collect();
    (tiles, intensities)
}

/// Each tile's intensity from the things on it, given as (tile, intensity): the loudest one's.
pub(crate) fn loudest_on_tile(things: impl Iterator<Item = (usize, u8)>) -> [u8; TILE_COUNT] {
    let mut intensities = default_intensities();
    let mut taken = 0u64;
    for (tile, intensity) in things {
        let bit = 1u64 << tile;
        intensities[tile] = if taken & bit == 0 {
            intensity
        } else {
            intensities[tile].max(intensity)
        };
        taken |= bit;
    }
    intensities
}
