//! The value lanes of a layer's Link by what they follow: the one list of their sources, which every
//! place that reads, sets or switches lanes goes through.

use super::modulation::source::ModulationAxis;
use super::{NativeLinkLayer, NativeValueLane};

/// What a value lane moves, in the order the menu shows a source's lanes.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum LaneKind {
    Velocity,
    FilterCutoff,
    FilterResonance,
    Bend,
}

pub(crate) const LANE_KIND_COUNT: usize = LaneKind::Bend as usize + 1;
pub(crate) const LANE_SOURCE_COUNT: usize = ModulationAxis::ALL.len();
/// What a tile gives the lanes of its notes.
pub(crate) const TILE_SOURCES: [ModulationAxis; 3] = [
    ModulationAxis::X,
    ModulationAxis::Y,
    ModulationAxis::Intensity,
];
pub(crate) const WHEELS: [ModulationAxis; LANE_SOURCE_COUNT - TILE_SOURCES.len()] = [
    ModulationAxis::PitchWheel,
    ModulationAxis::ModWheel,
    ModulationAxis::Pressure,
];

impl NativeLinkLayer {
    /// The lane of `kind` that follows `source`.
    fn lane(&self, source: ModulationAxis, kind: LaneKind) -> &NativeValueLane {
        let axis = match source {
            ModulationAxis::X => &self.x,
            ModulationAxis::Y => &self.y,
            ModulationAxis::Intensity => {
                return match kind {
                    LaneKind::Velocity => &self.intensity.velocity,
                    LaneKind::FilterCutoff => &self.intensity.filter_cutoff,
                    LaneKind::FilterResonance => &self.intensity.filter_resonance,
                    LaneKind::Bend => &self.intensity.bend,
                }
            }
            ModulationAxis::PitchWheel => return &self.pitch_wheel[kind as usize],
            ModulationAxis::ModWheel => return &self.mod_wheel[kind as usize],
            ModulationAxis::Pressure => return &self.pressure[kind as usize],
        };
        match kind {
            LaneKind::Velocity => &axis.velocity,
            LaneKind::FilterCutoff => &axis.filter_cutoff,
            LaneKind::FilterResonance => &axis.filter_resonance,
            LaneKind::Bend => &axis.bend,
        }
    }

    /// The lanes that follow `source`, in `LaneKind`'s order.
    pub(crate) fn lanes(&self, source: ModulationAxis) -> [&NativeValueLane; LANE_KIND_COUNT] {
        [
            LaneKind::Velocity,
            LaneKind::FilterCutoff,
            LaneKind::FilterResonance,
            LaneKind::Bend,
        ]
        .map(|kind| self.lane(source, kind))
    }

    /// Every value lane, by its source and kind.
    pub(crate) fn lanes_mut(
        &mut self,
    ) -> [[&mut NativeValueLane; LANE_KIND_COUNT]; LANE_SOURCE_COUNT] {
        let (x, y, intensity) = (&mut self.x, &mut self.y, &mut self.intensity);
        [
            [
                &mut x.velocity,
                &mut x.filter_cutoff,
                &mut x.filter_resonance,
                &mut x.bend,
            ],
            [
                &mut y.velocity,
                &mut y.filter_cutoff,
                &mut y.filter_resonance,
                &mut y.bend,
            ],
            [
                &mut intensity.velocity,
                &mut intensity.filter_cutoff,
                &mut intensity.filter_resonance,
                &mut intensity.bend,
            ],
            self.pitch_wheel.each_mut(),
            self.mod_wheel.each_mut(),
            self.pressure.each_mut(),
        ]
    }

    /// The lane of `kind` that follows `source` and averages with the others of its kind. None for
    /// Intensity > Velocity, which scales what the others play instead, and for a wheel's Bend,
    /// which adds to what they bend.
    pub(crate) fn averaged_lane(
        &self,
        source: ModulationAxis,
        kind: LaneKind,
    ) -> Option<&NativeValueLane> {
        let scales = (source, kind) == (ModulationAxis::Intensity, LaneKind::Velocity);
        let adds = source.wheel().is_some() && kind == LaneKind::Bend;
        (!scales && !adds).then(|| self.lane(source, kind))
    }

    /// The lanes of `kind` that follow one of `sources`, are on and average, each with its source.
    pub(crate) fn averaged_lanes_on<const N: usize>(
        &self,
        kind: LaneKind,
        sources: [ModulationAxis; N],
    ) -> impl Iterator<Item = (ModulationAxis, &NativeValueLane)> {
        sources
            .into_iter()
            .filter_map(move |source| Some((source, self.averaged_lane(source, kind)?)))
            .filter(|(_, lane)| lane.enabled)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::native_runner::link_fields::apply_link_binding_value;
    use serde_json::json;

    /// A lane switched on by its key is the one its source and kind name, in every list.
    #[test]
    fn a_lane_is_found_by_the_source_and_kind_its_key_names() {
        let kinds = [
            (LaneKind::Velocity, "velocity"),
            (LaneKind::FilterCutoff, "filterCutoff"),
            (LaneKind::FilterResonance, "filterResonance"),
            (LaneKind::Bend, "bend"),
        ];
        for (index, source) in ModulationAxis::ALL.into_iter().enumerate() {
            for (kind, name) in kinds {
                let mut link = NativeLinkLayer::default();
                for lane in link.lanes_mut().into_iter().flatten() {
                    lane.enabled = false;
                }
                let key = format!("{}.{name}.enabled", source.wire_name());
                assert!(apply_link_binding_value(&mut link, &key, json!(true)));
                for (listed, lanes) in link.lanes_mut().into_iter().enumerate() {
                    let on = lanes.map(|lane| lane.enabled);
                    let expected = kinds.map(|(other, _)| listed == index && other == kind);
                    assert_eq!(on, expected, "{key}");
                }
                for listed in ModulationAxis::ALL {
                    let on = link.lanes(listed).map(|lane| lane.enabled);
                    let expected = kinds.map(|(other, _)| listed == source && other == kind);
                    assert_eq!(on, expected, "{key}");
                }
                for (other, _) in kinds {
                    let on: Vec<_> = link
                        .averaged_lanes_on(other, ModulationAxis::ALL)
                        .map(|(on, _)| on)
                        .collect();
                    let scales = (source, kind) == (ModulationAxis::Intensity, LaneKind::Velocity);
                    let adds = source.wheel().is_some() && kind == LaneKind::Bend;
                    let averages = other == kind && !scales && !adds;
                    assert_eq!(on, [source][..usize::from(averages)], "{key}, {other:?}");
                }
            }
        }
    }
}
