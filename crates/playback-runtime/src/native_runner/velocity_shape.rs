//! An instrument's Vel Scale and Vel Curve, the last step of every velocity it plays, by their
//! saved and mapped fields.

use super::Value;
use platform_core::{VelocityCurve, VelocityShape};

pub(crate) const SCALE_FIELD: &str = "velocityScalePct";
pub(crate) const CURVE_FIELD: &str = "velocityCurve";
pub(crate) const MAX_SCALE_PCT: u16 = 200;
pub(crate) const CURVE_IDS: [&str; 3] = ["linear", "soft", "hard"];
const CURVES: [VelocityCurve; 3] = [
    VelocityCurve::Linear,
    VelocityCurve::Soft,
    VelocityCurve::Hard,
];

pub(crate) fn curve_id(curve: VelocityCurve) -> &'static str {
    match curve {
        VelocityCurve::Linear => "linear",
        VelocityCurve::Soft => "soft",
        VelocityCurve::Hard => "hard",
    }
}

pub(crate) fn is_velocity_shape_field(field: &str) -> bool {
    matches!(field, SCALE_FIELD | CURVE_FIELD)
}

/// Sets `field` to a saved, edited or mapped `value`; false when it changes nothing.
pub(super) fn set_velocity_shape_field(
    shape: &mut VelocityShape,
    field: &str,
    value: &Value,
) -> bool {
    let before = *shape;
    if field == SCALE_FIELD {
        if let Some(pct) = value.as_f64() {
            shape.scale_pct = pct.round().clamp(0.0, f64::from(MAX_SCALE_PCT)) as u16;
        }
    } else if let Some(at) = CURVE_IDS.iter().position(|id| value.as_str() == Some(id)) {
        shape.curve = CURVES[at];
    }
    *shape != before
}
