use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NoteBehavior {
    Hold,
    Oneshot,
}

impl NoteBehavior {
    pub const ALL: [Self; 2] = [Self::Oneshot, Self::Hold];

    pub const fn wire_name(self) -> &'static str {
        match self {
            Self::Hold => "hold",
            Self::Oneshot => "oneshot",
        }
    }

    pub fn from_wire_name(value: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|behavior| behavior.wire_name() == value)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VelocityCurve {
    Linear,
    Soft,
    Hard,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct GlobalSoundConfig {
    #[serde(rename = "velocityScalePct")]
    pub velocity_scale_pct: u16,
    #[serde(rename = "velocityCurve")]
    pub velocity_curve: VelocityCurve,
}

impl GlobalSoundConfig {
    /// `velocity` after Vel Curve and then Vel Scale, the last step before a note sounds.
    pub fn shape_velocity(&self, velocity: u8) -> u8 {
        let scale = (f32::from(self.velocity_scale_pct) / 100.0).clamp(0.0, 2.0);
        let normalized = f32::from(velocity.clamp(1, 127)) / 127.0;
        let shaped = match self.velocity_curve {
            VelocityCurve::Linear => normalized,
            VelocityCurve::Soft => normalized.sqrt(),
            VelocityCurve::Hard => normalized * normalized,
        };
        (shaped * 127.0 * scale).round().clamp(1.0, 127.0) as u8
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shape_velocity_curves_then_scales() {
        let shape = |velocity_scale_pct, velocity_curve| GlobalSoundConfig {
            velocity_scale_pct,
            velocity_curve,
        };
        assert_eq!(shape(50, VelocityCurve::Linear).shape_velocity(64), 32);
        assert_eq!(shape(100, VelocityCurve::Linear).shape_velocity(96), 96);
        assert_eq!(shape(100, VelocityCurve::Hard).shape_velocity(64), 32);
        assert_eq!(shape(200, VelocityCurve::Soft).shape_velocity(64), 127);
        assert_eq!(shape(0, VelocityCurve::Linear).shape_velocity(64), 1);
    }
}
