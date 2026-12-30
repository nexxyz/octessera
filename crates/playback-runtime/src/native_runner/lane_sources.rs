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

impl NativeLinkLayer {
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
        ]
    }

    /// The lane of `kind` that follows `source` and averages with the others of its kind. None for
    /// Intensity > Velocity, which scales what the others play instead.
    pub(crate) fn averaged_lane(
        &self,
        source: ModulationAxis,
        kind: LaneKind,
    ) -> Option<&NativeValueLane> {
        let (x, y, intensity) = (&self.x, &self.y, &self.intensity);
        Some(match (source, kind) {
            (ModulationAxis::X, LaneKind::Velocity) => &x.velocity,
            (ModulationAxis::X, LaneKind::FilterCutoff) => &x.filter_cutoff,
            (ModulationAxis::X, LaneKind::FilterResonance) => &x.filter_resonance,
            (ModulationAxis::X, LaneKind::Bend) => &x.bend,
            (ModulationAxis::Y, LaneKind::Velocity) => &y.velocity,
            (ModulationAxis::Y, LaneKind::FilterCutoff) => &y.filter_cutoff,
            (ModulationAxis::Y, LaneKind::FilterResonance) => &y.filter_resonance,
            (ModulationAxis::Y, LaneKind::Bend) => &y.bend,
            (ModulationAxis::Intensity, LaneKind::Velocity) => return None,
            (ModulationAxis::Intensity, LaneKind::FilterCutoff) => &intensity.filter_cutoff,
            (ModulationAxis::Intensity, LaneKind::FilterResonance) => &intensity.filter_resonance,
            (ModulationAxis::Intensity, LaneKind::Bend) => &intensity.bend,
        })
    }

    /// The lanes of `kind` that are on and average, each with its source.
    pub(crate) fn averaged_lanes_on(
        &self,
        kind: LaneKind,
    ) -> impl Iterator<Item = (ModulationAxis, &NativeValueLane)> {
        ModulationAxis::ALL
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
                for (other, _) in kinds {
                    let on: Vec<_> = link.averaged_lanes_on(other).map(|(on, _)| on).collect();
                    let scales = (source, kind) == (ModulationAxis::Intensity, LaneKind::Velocity);
                    let averages = other == kind && !scales;
                    assert_eq!(on, [source][..usize::from(averages)], "{key}, {other:?}");
                }
            }
        }
    }
}
