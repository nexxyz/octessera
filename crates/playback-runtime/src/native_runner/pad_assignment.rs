use super::pad::Pad;
use super::{json, Value};

/// What Assign put on a pad of a Sampler or Drum: its voice, a sample slot or a kit voice, 0-7,
/// with the Tune and Level stamped there.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct NativePadAssignment {
    pub(super) pad: Pad,
    pub(super) voice: usize,
    pub(super) level: Option<String>,
    pub(super) tune_semis: i8,
    pub(super) tune_cents: i8,
}

impl NativePadAssignment {
    pub(super) fn from_payload(
        [x, y, voice]: [usize; 3],
        level: &Option<String>,
        tune_semis: Option<i8>,
        tune_cents: Option<i8>,
    ) -> Self {
        Self {
            pad: Pad::of_tile(x, y),
            voice: voice.min(7),
            level: stamp_level(level),
            tune_semis: stamp_offset(tune_semis, 24),
            tune_cents: stamp_offset(tune_cents, 100),
        }
    }

    fn add_tune(&self, saved: &mut Value) {
        if self.tune_semis != 0 {
            saved["tuneSemis"] = self.tune_semis.into();
        }
        if self.tune_cents != 0 {
            saved["tuneCents"] = self.tune_cents.into();
        }
    }
}

pub(super) fn stamp_offset(offset: Option<i8>, limit: i8) -> i8 {
    offset.map_or(0, |offset| offset.clamp(-limit, limit))
}

pub(super) fn stamp_level(level: &Option<String>) -> Option<String> {
    level
        .clone()
        .filter(|level| matches!(level.as_str(), "high" | "medium" | "low"))
}

pub(super) fn sample_assignments_payload(assignments: &[NativePadAssignment]) -> Value {
    assignments
        .iter()
        .map(|assignment| {
            let (x, y) = assignment.pad.tile();
            let mut saved = json!({
                "x": x,
                "y": y,
                "sampleSlot": assignment.voice,
                "level": assignment.level,
            });
            assignment.add_tune(&mut saved);
            saved
        })
        .collect()
}

pub(super) fn drum_assignments_payload(assignments: &[NativePadAssignment]) -> Value {
    assignments
        .iter()
        .map(|assignment| {
            let (x, y) = assignment.pad.tile();
            let mut saved = json!({
                "x": x,
                "y": y,
                "voice": assignment.voice,
            });
            if let Some(level) = &assignment.level {
                saved["level"] = level.as_str().into();
            }
            assignment.add_tune(&mut saved);
            saved
        })
        .collect()
}
