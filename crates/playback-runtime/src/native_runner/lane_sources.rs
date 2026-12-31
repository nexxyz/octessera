//! The value lanes of a layer's Link by what they follow: the one list of their sources, which every
//! place that reads, sets or switches lanes goes through.

use super::modulation::source::ModulationAxis;
use super::{NativeLinkLayer, NativeValueLane};

platform_core::wire_name_enum! {
    /// What a value lane moves, in the order the menu shows a source's lanes.
    #[derive(Clone, Copy, Debug, Eq, PartialEq)]
    pub(crate) enum LaneKind {
        Velocity => "velocity",
        FilterCutoff => "filterCutoff",
        FilterResonance => "filterResonance",
        Bend => "bend",
    }
}

pub(crate) const LANE_KIND_COUNT: usize = LaneKind::ALL.len();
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
    pub(crate) fn lane(&self, source: ModulationAxis, kind: LaneKind) -> &NativeValueLane {
        &self.lanes[source as usize][kind as usize]
    }

    #[cfg(test)]
    pub(crate) fn lane_mut(
        &mut self,
        source: ModulationAxis,
        kind: LaneKind,
    ) -> &mut NativeValueLane {
        &mut self.lanes[source as usize][kind as usize]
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
        for (index, source) in ModulationAxis::ALL.into_iter().enumerate() {
            for kind in LaneKind::ALL {
                let mut link = NativeLinkLayer::default();
                for lane in link.lanes.iter_mut().flatten() {
                    lane.enabled = false;
                }
                let key = format!("{}.{}.enabled", source.wire_name(), kind.wire_name());
                assert!(apply_link_binding_value(&mut link, &key, json!(true)));
                for (listed, lanes) in link.lanes.iter().enumerate() {
                    let on = lanes.map(|lane| lane.enabled);
                    let expected = LaneKind::ALL.map(|other| listed == index && other == kind);
                    assert_eq!(on, expected, "{key}");
                }
                for other in LaneKind::ALL {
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
