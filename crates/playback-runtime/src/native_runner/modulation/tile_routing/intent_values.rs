use super::super::super::{
    LaneCurve, NativeLinkIntensity, NativeLinkLayer, NativeValueLane, GRID_HEIGHT, GRID_WIDTH,
};
use crate::native_runner::instrument_runtime::BASE_TRIGGER_VELOCITY;
use platform_core::{IntensityScale, MusicalEvent, TileTriggerIntent};
use realtime_engine::synth::{FILTER_CUTOFF_CC, FILTER_RESONANCE_CC};

/// A value lane's input: the tile a press came from, if any, and the intensity it plays at
/// after Amount and Offset, at least 1.
#[derive(Clone, Copy)]
pub(in crate::native_runner) struct LaneInput {
    pub(in crate::native_runner) tile: Option<(usize, usize)>,
    pub(in crate::native_runner) level: u8,
}

impl LaneInput {
    /// The input of `intent`, whose intensity its mapping already put through Amount and Offset.
    pub(in crate::native_runner) fn of_intent(intent: &TileTriggerIntent) -> Self {
        Self {
            tile: Some((intent.x, intent.y)),
            level: intent.intensity.max(1),
        }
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
            intensity_lane_value(level, &self.velocity).clamp(1, 127)
        } else {
            BASE_TRIGGER_VELOCITY
        }
    }
}

/// An Intensity lane's value at `level`, as an X/Y lane's along a 128-tile axis.
fn intensity_lane_value(level: u8, lane: &NativeValueLane) -> u8 {
    value_from_lane(usize::from(level), 128, lane)
}

pub(in crate::native_runner) fn cc_events_from_intent(
    input: LaneInput,
    sense: &NativeLinkLayer,
    channel: u8,
) -> Vec<MusicalEvent> {
    let mut events = Vec::new();
    let channel = channel.min(15);
    let lanes = |x: &NativeValueLane, y: &NativeValueLane, intensity: &NativeValueLane| {
        lane_average(input, x, y, intensity)
    };
    for (controller, value) in [
        (
            FILTER_CUTOFF_CC,
            lanes(
                &sense.x.filter_cutoff,
                &sense.y.filter_cutoff,
                &sense.intensity.filter_cutoff,
            ),
        ),
        (
            FILTER_RESONANCE_CC,
            lanes(
                &sense.x.filter_resonance,
                &sense.y.filter_resonance,
                &sense.intensity.filter_resonance,
            ),
        ),
    ] {
        if let Some(value) = value {
            events.push(MusicalEvent::Cc {
                channel,
                controller,
                value,
            });
        }
    }
    events
}

/// The bend `sense`'s X/Y and Intensity Bend lanes give `input`, as a 14-bit share of the range.
pub(in crate::native_runner) fn bend_share_from_intent(
    input: LaneInput,
    sense: &NativeLinkLayer,
) -> Option<u16> {
    lane_average(input, &sense.x.bend, &sense.y.bend, &sense.intensity.bend).map(bend_lane_position)
}

/// The value of the X, Y and Intensity lanes of one kind: the enabled one, or the average of
/// those enabled. A press from no tile has only its Intensity lane.
fn lane_average(
    input: LaneInput,
    x: &NativeValueLane,
    y: &NativeValueLane,
    intensity: &NativeValueLane,
) -> Option<u8> {
    let (sum, count) = [
        input
            .tile
            .filter(|_| x.enabled)
            .map(|(column, _)| value_from_lane(column, GRID_WIDTH, x)),
        input
            .tile
            .filter(|_| y.enabled)
            .map(|(_, row)| value_from_lane(row, GRID_HEIGHT, y)),
        intensity
            .enabled
            .then(|| intensity_lane_value(input.level, intensity)),
    ]
    .into_iter()
    .flatten()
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
    let mut values = Vec::new();
    if sense.x.velocity.enabled {
        values.push(value_from_lane(intent.x, GRID_WIDTH, &sense.x.velocity));
    }
    if sense.y.velocity.enabled {
        values.push(value_from_lane(intent.y, GRID_HEIGHT, &sense.y.velocity));
    }
    if values.is_empty() {
        return None;
    }
    Some(
        ((values.iter().map(|value| u16::from(*value)).sum::<u16>() / values.len() as u16)
            .clamp(1, 127)) as u8,
    )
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
