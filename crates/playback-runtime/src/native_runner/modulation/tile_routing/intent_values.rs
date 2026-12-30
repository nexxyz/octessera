use super::super::super::{LaneCurve, NativeLinkIntensity, NativeLinkLayer, NativeValueLane};
use crate::native_runner::instrument_runtime::BASE_TRIGGER_VELOCITY;
use crate::native_runner::lane_sources::{LaneKind, TILE_SOURCES, WHEELS};
use crate::native_runner::modulation::source::ModulationAxis;
use crate::native_runner::slot_bend::fraction;
use crate::native_runner::slot_control::ControlValue;
use crate::native_runner::wheels::WheelPositions;
use platform_core::{IntensityScale, TileTriggerIntent, GRID_HEIGHT, GRID_WIDTH};

/// How many intensities an event can have.
pub(in crate::native_runner) const INTENSITY_LEVELS: usize = 128;

/// Where a tile's event stands on what a tile gives the value lanes: its column and row, and the
/// intensity it plays at after Amount and Offset, at least 1.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::native_runner) struct TilePlace {
    x: u8,
    y: u8,
    intensity: u8,
}

impl TilePlace {
    /// The place of `intent`, whose intensity its mapping already put through Amount and Offset.
    pub(in crate::native_runner) fn of_intent(intent: &TileTriggerIntent) -> Self {
        Self {
            x: intent.x as u8,
            y: intent.y as u8,
            intensity: intent.intensity.max(1),
        }
    }
}

/// A layer's value lanes with where its keyboard's wheels stand now.
#[derive(Clone, Copy)]
pub(in crate::native_runner) struct LayerLanes<'a> {
    pub(in crate::native_runner) link: &'a NativeLinkLayer,
    /// None until one moves.
    pub(in crate::native_runner) wheels: Option<&'a WheelPositions>,
}

#[cfg(test)]
impl<'a> LayerLanes<'a> {
    /// The lanes of `link` under wheels that never moved.
    pub(in crate::native_runner) fn at_rest(link: &'a NativeLinkLayer) -> Self {
        Self { link, wheels: None }
    }
}

impl<'a> LayerLanes<'a> {
    /// The lanes of `kind` that are on and average, a wheel's once it has moved.
    pub(in crate::native_runner) fn averaged_on(
        self,
        kind: LaneKind,
    ) -> impl Iterator<Item = (ModulationAxis, &'a NativeValueLane)> {
        let by_wheels = self.wheels.into_iter().flat_map(move |wheels| {
            let lanes = self.link.averaged_lanes_on(kind, WHEELS);
            lanes.filter(|(source, _)| wheels.position(*source).is_some())
        });
        let by_tile = self.link.averaged_lanes_on(kind, TILE_SOURCES);
        by_tile.chain(by_wheels)
    }

    /// `lane`'s value where `tile` or a wheel stands on its `source`; none where neither does,
    /// which leaves the lane out.
    fn value(
        &self,
        tile: Option<TilePlace>,
        source: ModulationAxis,
        lane: &NativeValueLane,
    ) -> Option<u8> {
        let (index, size) = match source {
            ModulationAxis::X => (tile?.x, GRID_WIDTH),
            ModulationAxis::Y => (tile?.y, GRID_HEIGHT),
            ModulationAxis::Intensity => (tile?.intensity, INTENSITY_LEVELS),
            ModulationAxis::PitchWheel | ModulationAxis::ModWheel | ModulationAxis::Pressure => {
                let position = self.wheels?.position(source)?;
                return Some(value_at_wheel(source, position, lane).round() as u8);
            }
        };
        Some(value_from_lane(usize::from(index), size, lane))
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

    /// The velocity an intensity `level` plays at: its Velocity lane's value, or the base
    /// velocity with the lane off.
    pub(in crate::native_runner) fn velocity(&self, level: u8) -> u8 {
        if self.velocity.enabled {
            value_from_lane(usize::from(level), INTENSITY_LEVELS, &self.velocity).clamp(1, 127)
        } else {
            BASE_TRIGGER_VELOCITY
        }
    }
}

/// What `lanes` move for `tile`, in the order it is sent: the filter, then the bend.
pub(in crate::native_runner) fn lane_values(
    tile: Option<TilePlace>,
    lanes: LayerLanes<'_>,
) -> impl Iterator<Item = ControlValue> {
    let average = |kind| lane_average(tile, lanes, kind);
    [
        average(LaneKind::FilterCutoff).map(ControlValue::Cutoff),
        average(LaneKind::FilterResonance).map(ControlValue::Resonance),
        average(LaneKind::Bend).map(|value| ControlValue::Bend(bend_lane_position(value))),
    ]
    .into_iter()
    .flatten()
}

/// The value of `lanes` of `kind` for `tile` and the wheels: the one that is on, or the average of
/// those that are.
pub(in crate::native_runner) fn lane_average(
    tile: Option<TilePlace>,
    lanes: LayerLanes<'_>,
    kind: LaneKind,
) -> Option<u8> {
    let (sum, count) = lanes
        .averaged_on(kind)
        .filter_map(|(source, lane)| lanes.value(tile, source, lane))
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

/// The share of an instrument's Bend Range, -1 to 1, the wheels of `lanes` bend it by together.
pub(in crate::native_runner) fn wheel_bend(lanes: LayerLanes<'_>) -> f32 {
    let Some(wheels) = lanes.wheels else {
        return 0.0;
    };
    WHEELS
        .into_iter()
        .filter_map(|source| {
            let position = wheels.position(source)?;
            let lane = lanes.link.lanes(source)[LaneKind::Bend as usize];
            lane.enabled
                .then(|| fraction(wheel_bend_position(value_at_wheel(source, position, lane))))
        })
        .sum()
}

/// `value`, finer than a MIDI value, as a 14-bit pitch bend: 64 is no bend, as on a Bend lane a
/// tile moves.
fn wheel_bend_position(value: f64) -> u16 {
    let position = if value <= 64.0 {
        value * 128.0
    } else {
        8192.0 + (value - 64.0) * 8191.0 / 63.0
    };
    position.round() as u16
}

/// `lane`'s value for a wheel at `position`, finer than a MIDI value. Its middle plays the middle of
/// From and To, rounded as a tile's is, so From 0 To 127 plays each position as it came and a pitch
/// wheel let go bends nothing on any range around 64. Curve rises from the end the wheel rests at,
/// and on the pitch wheel, which rests in its middle, from there to both ends.
fn value_at_wheel(source: ModulationAxis, position: f64, lane: &NativeValueLane) -> f64 {
    let shaped = match (lane.curve, source) {
        (LaneCurve::Curve, ModulationAxis::PitchWheel) => {
            let off_middle = position * 2.0 - 1.0;
            0.5 + off_middle * off_middle.abs() / 2.0
        }
        (LaneCurve::Curve, _) => position * position,
        _ => position,
    };
    let (from, to) = (f64::from(lane.from), f64::from(lane.to));
    let middle = ((from + to) / 2.0).round();
    if shaped <= 0.5 {
        from + shaped * 2.0 * (middle - from)
    } else {
        middle + (shaped - 0.5) * 2.0 * (to - middle)
    }
}

pub(in crate::native_runner) fn velocity_from_intent(
    intent: &TileTriggerIntent,
    lanes: LayerLanes<'_>,
) -> Option<u8> {
    let tile = Some(TilePlace::of_intent(intent));
    let velocity = lane_average(tile, lanes, LaneKind::Velocity)?;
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::native_runner::midi_cc_in::cc_normalized;
    use crate::runtime::{CHANNEL_PRESSURE, PITCH_BEND};

    fn lane(from: u8, to: u8) -> NativeValueLane {
        NativeValueLane {
            enabled: true,
            from,
            to,
            ..NativeValueLane::bend_default()
        }
    }

    /// From 0 To 127 plays a wheel as it came: all 14 bits of a pitch wheel's bend, and all 7 of
    /// the other two.
    #[test]
    fn a_wheel_over_the_whole_range_plays_as_it_came() {
        for bend in 0..=16383 {
            let value = value_at_wheel(
                ModulationAxis::PitchWheel,
                cc_normalized(PITCH_BEND, bend),
                &lane(0, 127),
            );
            assert_eq!(wheel_bend_position(value), bend);
        }
        for pressure in 0..=127 {
            let value = value_at_wheel(
                ModulationAxis::Pressure,
                cc_normalized(CHANNEL_PRESSURE, pressure),
                &lane(0, 127),
            );
            assert_eq!(value.round() as u16, pressure);
        }
    }

    /// Curve moves the pitch wheel slowly around its middle, where it rests, and alike both ways; the
    /// other two rest at the bottom and rise slowly from there.
    #[test]
    fn curve_starts_slowly_from_where_the_wheel_rests() {
        let curved = NativeValueLane {
            curve: LaneCurve::Curve,
            ..lane(0, 128)
        };
        let at = |wheel| [0.0, 0.25, 0.5, 0.75, 1.0].map(|at| value_at_wheel(wheel, at, &curved));
        assert_eq!(
            at(ModulationAxis::PitchWheel),
            [0.0, 48.0, 64.0, 80.0, 128.0]
        );
        for wheel in [ModulationAxis::ModWheel, ModulationAxis::Pressure] {
            assert_eq!(at(wheel), [0.0, 8.0, 32.0, 72.0, 128.0]);
        }
    }

    #[test]
    fn a_pitch_wheel_let_go_bends_nothing_on_a_range_around_64() {
        let middle = cc_normalized(PITCH_BEND, 8192);
        for (from, to) in [(0, 127), (127, 0), (32, 96), (96, 32), (63, 65), (1, 127)] {
            let value = value_at_wheel(ModulationAxis::PitchWheel, middle, &lane(from, to));
            assert_eq!(wheel_bend_position(value), 8192, "{from} to {to}");
        }
    }
}
