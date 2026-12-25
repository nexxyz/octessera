use super::{json, Value, GRID_HEIGHT, GRID_WIDTH};

/// A pad of a Sampler (its sample slot) or a Drum (its voice), 0-7, assigned to a tile, with what
/// Assign stamped there.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct NativePadAssignment {
    pub(super) x: usize,
    pub(super) y: usize,
    pub(super) pad: usize,
    pub(super) level: Option<String>,
    pub(super) tune_semis: i8,
    pub(super) tune_cents: i8,
}

impl NativePadAssignment {
    pub(super) fn from_payload(
        [x, y, pad]: [usize; 3],
        level: &Option<String>,
        tune_semis: Option<i8>,
        tune_cents: Option<i8>,
    ) -> Self {
        Self {
            x: x.min(GRID_WIDTH - 1),
            y: y.min(GRID_HEIGHT - 1),
            pad: pad.min(7),
            level: tile_level(level),
            tune_semis: tile_offset(tune_semis, 24),
            tune_cents: tile_offset(tune_cents, 100),
        }
    }

    fn add_tune(&self, tile: &mut Value) {
        if self.tune_semis != 0 {
            tile["tuneSemis"] = self.tune_semis.into();
        }
        if self.tune_cents != 0 {
            tile["tuneCents"] = self.tune_cents.into();
        }
    }
}

pub(super) fn tile_offset(offset: Option<i8>, limit: i8) -> i8 {
    offset.map_or(0, |offset| offset.clamp(-limit, limit))
}

pub(super) fn tile_level(level: &Option<String>) -> Option<String> {
    level
        .clone()
        .filter(|level| matches!(level.as_str(), "high" | "medium" | "low"))
}

pub(super) fn sample_assignments_payload(assignments: &[NativePadAssignment]) -> Value {
    assignments
        .iter()
        .map(|assignment| {
            let mut tile = json!({
                "x": assignment.x,
                "y": assignment.y,
                "sampleSlot": assignment.pad,
                "level": assignment.level,
            });
            assignment.add_tune(&mut tile);
            tile
        })
        .collect()
}

pub(super) fn drum_assignments_payload(assignments: &[NativePadAssignment]) -> Value {
    assignments
        .iter()
        .map(|assignment| {
            let mut tile = json!({
                "x": assignment.x,
                "y": assignment.y,
                "voice": assignment.pad,
            });
            if let Some(level) = &assignment.level {
                tile["level"] = level.as_str().into();
            }
            assignment.add_tune(&mut tile);
            tile
        })
        .collect()
}
