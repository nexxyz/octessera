use super::super::super::{LaneCurve, NativeLinkIntensity, NativeLinkLayer, NativeValueLane};
use crate::native_runner::instrument_runtime::BASE_TRIGGER_VELOCITY;
use crate::native_runner::lane_sources::{LaneKind, LANE_SOURCE_COUNT};
use crate::native_runner::modulation::source::ModulationAxis;
use crate::native_runner::slot_control::ControlValue;
use platform_core::{IntensityScale, TileTriggerIntent};

/// Where a press stands on what the value lanes follow, by `ModulationAxis`: its tile's column and
/// row, and the intensity it plays at after Amount and Offset, at least 1. None where it stands
/// nowhere, which leaves that source's lanes out.
#[derive(Clone, Copy)]
pub(in crate::native_runner) struct LaneInput([Option<u8>; LANE_SOURCE_COUNT]);

impl LaneInput {
    /// The input of `intent`, whose intensity its mapping already put through Amount and Offset.
    pub(in crate::native_runner) fn of_intent(intent: &TileTriggerIntent) -> Self {
        Self([
            Some(intent.x as u8),
            Some(intent.y as u8),
            Some(intent.intensity.max(1)),
        ])
    }

    /// The input of a key from no tile at `level`.
    pub(in crate::native_runner) fn of_level(level: u8) -> Self {
        Self([None, None, Some(level.max(1))])
    }

    /// `lane`'s value where this stands on its `source`.
    fn value(&self, source: ModulationAxis, lane: &NativeValueLane) -> Option<u8> {
        let position = self.0[source as usize]?;
        Some(value_from_lane(usize::from(position), source.size(), lane))
    }
}

impl NativeLinkIntensity {
    /// The Amount and Offset the layer's mapping turns a tile's intensity with.
    pub(in crate::native_runner) fn scale(&self) -> IntensityScale {
        IntensityScale {
            amount_pct: self.amount_pct,
            offset: self.offset,
        }
    }

    /// `intensity` scaled by Amount and moved by Offset, inside 0..127.
    pub(in crate::native_runner) fn level(&self, intensity: u8) -> u8 {
        self.scale().level(intensity)
    }

    /// The level a key pressed at `velocity` plays at, its velocity being its intensity; None
    /// when it plays nothing: a key-up (velocity 0), or a key Amount and Offset take to 0.
    pub(in crate::native_runner) fn key_level(&self, velocity: u8) -> Option<u8> {
        (velocity > 0)
            .then(|| self.level(velocity))
            .filter(|level| *level > 0)
    }

    /// The velocity an intensity `level` plays at: its Velocity lane's value, or the base
    /// velocity with the lane off.
    pub(in crate::native_runner) fn velocity(&self, level: u8) -> u8 {
        if self.velocity.enabled {
            let size = ModulationAxis::Intensity.size();
            value_from_lane(usize::from(level), size, &self.velocity).clamp(1, 127)
        } else {
            BASE_TRIGGER_VELOCITY
        }
    }
}

/// What `sense`'s lanes move for `input`, in the order it is sent: the filter, then the
/// bend.
pub(in crate::native_runner) fn lane_values(
    input: LaneInput,
    sense: &NativeLinkLayer,
) -> impl Iterator<Item = ControlValue> {
    let lanes = |kind| lane_average(input, sense, kind);
    [
        lanes(LaneKind::FilterCutoff).map(ControlValue::Cutoff),
        lanes(LaneKind::FilterResonance).map(ControlValue::Resonance),
        lanes(LaneKind::Bend).map(|value| ControlValue::Bend(bend_lane_position(value))),
    ]
    .into_iter()
    .flatten()
}

/// The value of `sense`'s lanes of `kind` at `input`: the one that is on, or the average of those
/// that are.
fn lane_average(input: LaneInput, sense: &NativeLinkLayer, kind: LaneKind) -> Option<u8> {
    let (sum, count) = sense
        .averaged_lanes_on(kind)
        .filter_map(|(source, lane)| input.value(source, lane))
        .fold((0u16, 0u16), |(sum, count), value| {
            (sum + u16::from(value), count + 1)
        });
    (count > 0).then(|| (sum / count) as u8)
}

/// A Bend lane's value as a 14-bit pitch bend: 64 is no bend, 0 and 127 the ends of its range.
pub(in crate::native_runner) fn bend_lane_position(value: u8) -> u16 {
    if value <= 64 {
        u16::from(value) * 128
    } else {
        (8192 + (u32::from(value) - 64) * 8191 / 63) as u16
    }
}

pub(in crate::native_runner) fn velocity_from_intent(
    intent: &TileTriggerIntent,
    sense: &NativeLinkLayer,
) -> Option<u8> {
    let velocity = lane_average(LaneInput::of_intent(intent), sense, LaneKind::Velocity)?;
    Some(velocity.clamp(1, 127))
}

pub(in crate::native_runner) fn value_from_lane(
    index: usize,
    size: usize,
    lane: &NativeValueLane,
) -> u8 {
    let size = size.max(1);
    let shifted = ((index as i32 + lane.grid_offset).rem_euclid(size as i32)) as f32;
    let norm = (shifted / (size.saturating_sub(1).max(1) as f32)).clamp(0.0, 1.0);
    let shaped = if lane.curve == LaneCurve::Curve {
        norm * norm
    } else {
        norm
    };
    (f32::from(lane.from) + shaped * (f32::from(lane.to) - f32::from(lane.from)))
        .round()
        .clamp(
            f32::from(lane.from.min(lane.to)),
            f32::from(lane.from.max(lane.to)),
        ) as u8
}
