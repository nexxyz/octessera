use super::config_dto::DrumDto;
use super::drum_config::DEFAULT_BASE_VELOCITY;
use super::pad_assignment::{drum_assignments_payload, NativePadAssignment};
use super::{json, Value};

/// A Drum kit's pads: the tiles they are assigned to and how hard and how high a hit on them
/// plays. The runtime alone reads these; the kit's sound, which the engine plays, stays in
/// `NativeInstrumentSlot::drum_config`. A patch saves both as the slot's one `drum` block.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct NativeDrumPads {
    pub(super) assignments: Vec<NativePadAssignment>,
    pub(crate) base_velocity: u8,
    pub(crate) velocity_levels_enabled: bool,
    pub(crate) velocity_high: u8,
    pub(crate) velocity_medium: u8,
    pub(crate) velocity_low: u8,
    pub(crate) follow_transpose: bool,
    pub(crate) follow_pitch: bool,
}

impl Default for NativeDrumPads {
    fn default() -> Self {
        Self {
            assignments: Vec::new(),
            base_velocity: DEFAULT_BASE_VELOCITY,
            velocity_levels_enabled: true,
            velocity_high: 120,
            velocity_medium: 85,
            velocity_low: 45,
            follow_transpose: false,
            follow_pitch: false,
        }
    }
}

impl NativeDrumPads {
    pub(super) fn from_payload(drum: &DrumDto) -> Self {
        let default = Self::default();
        let levels = drum.velocity_levels.as_ref();
        let velocity = |value: Option<u8>, default: u8| value.map_or(default, |v| v.clamp(1, 127));
        Self {
            assignments: drum
                .assignments
                .iter()
                .flatten()
                .filter_map(|tile| {
                    Some(NativePadAssignment::from_payload(
                        [tile.x?, tile.y?, tile.voice?].map(usize::from),
                        &tile.level,
                        tile.tune_semis,
                        tile.tune_cents,
                    ))
                })
                .collect(),
            base_velocity: velocity(drum.base_velocity, default.base_velocity),
            velocity_levels_enabled: drum
                .velocity_levels_enabled
                .unwrap_or(default.velocity_levels_enabled),
            velocity_high: velocity(levels.and_then(|levels| levels.high), default.velocity_high),
            velocity_medium: velocity(
                levels.and_then(|levels| levels.medium),
                default.velocity_medium,
            ),
            velocity_low: velocity(levels.and_then(|levels| levels.low), default.velocity_low),
            follow_transpose: drum.follow_transpose.unwrap_or(default.follow_transpose),
            follow_pitch: drum.follow_pitch.unwrap_or(default.follow_pitch),
        }
    }

    /// The slot's saved `drum` block: `kit`, its sound, with these pads.
    pub(super) fn payload_with(&self, kit: &Value) -> Value {
        let mut drum = kit.clone();
        drum["assignments"] = drum_assignments_payload(&self.assignments);
        drum["velocityLevels"] = json!({
            "high": self.velocity_high,
            "medium": self.velocity_medium,
            "low": self.velocity_low,
        });
        drum["baseVelocity"] = self.base_velocity.into();
        drum["velocityLevelsEnabled"] = self.velocity_levels_enabled.into();
        drum["followTranspose"] = self.follow_transpose.into();
        drum["followPitch"] = self.follow_pitch.into();
        drum
    }

    /// The velocity a tile stamped with `level` plays before the trigger velocity scales it: its
    /// Vel Level, or Base Vel for a Base tile and for every tile while Vel Levels is off.
    pub(super) fn tile_velocity(&self, level: Option<&str>) -> u8 {
        match level.filter(|_| self.velocity_levels_enabled) {
            Some("high") => self.velocity_high,
            Some("medium") => self.velocity_medium,
            Some("low") => self.velocity_low,
            _ => self.base_velocity,
        }
    }

    /// The On/Off row `field` (`drum.followPitch`).
    pub(super) fn switch_mut(&mut self, field: &str) -> Option<&mut bool> {
        Some(match field {
            "drum.followTranspose" => &mut self.follow_transpose,
            "drum.followPitch" => &mut self.follow_pitch,
            "drum.velocityLevelsEnabled" => &mut self.velocity_levels_enabled,
            _ => return None,
        })
    }

    /// The velocity row `field` (`drum.velocityLevels.high`).
    pub(super) fn velocity_mut(&mut self, field: &str) -> Option<&mut u8> {
        Some(match field {
            "drum.baseVelocity" => &mut self.base_velocity,
            "drum.velocityLevels.high" => &mut self.velocity_high,
            "drum.velocityLevels.medium" => &mut self.velocity_medium,
            "drum.velocityLevels.low" => &mut self.velocity_low,
            _ => return None,
        })
    }
}
