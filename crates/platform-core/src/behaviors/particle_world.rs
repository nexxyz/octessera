//! The fine-grained world Boids, Orbit and Physarum move in: `UNIT` steps per tile.

use crate::behaviors::native_impl::grid_transitions::TILE_COUNT;
use crate::behaviors::native_impl::tile_strength::{loudest_on_tile, strength_intensity};
use crate::grid::{grid_index, GRID_HEIGHT, GRID_WIDTH};
use serde_json::Value;

pub(super) const UNIT: i16 = 16;
pub(super) const WORLD_MAX_X: i16 = (GRID_WIDTH as i16 - 1) * UNIT + 15;
pub(super) const WORLD_MAX_Y: i16 = (GRID_HEIGHT as i16 - 1) * UNIT + 15;

/// A saved world's count now and the count still to grow to: a count raised above the saved
/// `activeCount` loads at the saved one, so the next step grows the new members the way a live
/// edit does instead of starting them from unset positions.
pub(super) fn count_to_grow(v: &Value, requested: usize) -> (usize, Option<usize>) {
    match v.get("activeCount").and_then(Value::as_u64) {
        Some(saved) if (1..requested as u64).contains(&saved) => (saved as usize, Some(requested)),
        _ => (requested, None),
    }
}

/// One coordinate or velocity per particle slot, each clamped, missing slots at `default`.
pub(super) fn particle_axis(
    values: Option<&[Value]>,
    default: i16,
    min: i16,
    max: i16,
    slots: usize,
) -> Vec<i16> {
    let mut axis = values
        .unwrap_or_default()
        .iter()
        .map(|value| {
            value
                .as_i64()
                .unwrap_or(i64::from(default))
                .clamp(i64::from(min), i64::from(max)) as i16
        })
        .collect::<Vec<_>>();
    axis.resize(slots, default);
    axis.truncate(slots);
    axis
}

pub(super) fn world_tile(x: i16, y: i16) -> usize {
    grid_index(
        (x / UNIT).clamp(0, GRID_WIDTH as i16 - 1) as usize,
        (y / UNIT).clamp(0, GRID_HEIGHT as i16 - 1) as usize,
    )
}

/// The tiles any of the first `count` particles is on.
pub(super) fn occupied_tiles(x: &[i16], y: &[i16], count: usize) -> Vec<bool> {
    let mut occupied = vec![false; TILE_COUNT];
    for i in 0..count {
        occupied[world_tile(x[i], y[i])] = true;
    }
    occupied
}

/// The intensity of each tile the first `count` particles are on, by the fastest one's speed, the
/// loudest at `full_speed`.
pub(super) fn speed_intensities(
    (x, y): (&[i16], &[i16]),
    (vx, vy): (&[i16], &[i16]),
    count: usize,
    full_speed: f32,
) -> [u8; TILE_COUNT] {
    loudest_on_tile((0..count).map(|i| {
        let (vx, vy) = (f32::from(vx[i]), f32::from(vy[i]));
        let speed = (vx * vx + vy * vy).sqrt();
        (
            world_tile(x[i], y[i]),
            strength_intensity(speed, full_speed),
        )
    }))
}

/// True while none of the first `count` particles has been placed yet.
pub(super) fn unplaced(x: &[i16], y: &[i16], count: usize) -> bool {
    x.iter().take(count).all(|v| *v == 0) && y.iter().take(count).all(|v| *v == 0)
}

/// Keeps a position on `0..=max` and turns its velocity back inward at either edge.
pub(super) fn bounce_axis(position: &mut i16, velocity: &mut i16, max: i16) {
    if *position < 0 {
        *position = 0;
        *velocity = velocity.abs()
    }
    if *position > max {
        *position = max;
        *velocity = -velocity.abs()
    }
}
