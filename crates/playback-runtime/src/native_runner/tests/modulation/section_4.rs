use super::*;
use crate::native_runner::link_fields::apply_link_binding_value;
use crate::native_runner::modulation::tile_routing::{
    bend_lane_position, lane_values, value_from_lane, velocity_from_intent, LayerLanes, TilePlace,
};
use crate::native_runner::slot_control::ControlValue;

fn lane(from: u8, to: u8, curve: &str) -> NativeValueLane {
    NativeValueLane {
        enabled: true,
        from,
        to,
        grid_offset: 0,
        curve: LaneCurve::from_wire_name(curve).unwrap(),
    }
}

fn intent(x: usize, y: usize) -> TileTriggerIntent {
    TileTriggerIntent {
        x,
        y,
        degree: 0,
        kind: platform_core::TileTriggerKind::Activate,
        intensity: platform_core::DEFAULT_TILE_INTENSITY,
    }
}

fn moved(intent: &TileTriggerIntent, sense: &NativeLinkLayer) -> Vec<ControlValue> {
    lane_values(
        Some(TilePlace::of_intent(intent)),
        LayerLanes::at_rest(sense),
    )
    .collect()
}

#[test]
pub(crate) fn linear_lane_midpoint_is_arithmetic_midpoint() {
    let linear = lane(20, 100, "linear");

    assert_eq!(value_from_lane(1, 3, &linear), 60);
}

#[test]
pub(crate) fn curve_lane_midpoint_is_quadratic_and_bounded() {
    let linear = lane(20, 100, "linear");
    let curve = lane(20, 100, "curve");

    assert_eq!(value_from_lane(1, 3, &curve), 40);
    assert_ne!(
        value_from_lane(1, 3, &curve),
        value_from_lane(1, 3, &linear)
    );
    assert!((20..=100).contains(&value_from_lane(1, 3, &curve)));
}

#[test]
pub(crate) fn curve_lane_endpoints_and_reversed_ranges_are_preserved() {
    let ascending = lane(20, 100, "curve");
    assert_eq!(value_from_lane(0, 3, &ascending), 20);
    assert_eq!(value_from_lane(2, 3, &ascending), 100);

    let descending = lane(100, 20, "curve");
    assert_eq!(value_from_lane(0, 3, &descending), 100);
    assert_eq!(value_from_lane(1, 3, &descending), 80);
    assert_eq!(value_from_lane(2, 3, &descending), 20);
    assert!((20..=100).contains(&value_from_lane(1, 3, &descending)));
}

#[test]
pub(crate) fn curve_applies_to_velocity_cutoff_and_resonance_on_both_axes() {
    for (use_x, expected) in [(true, 18), (false, 61)] {
        let mut sense = NativeLinkLayer::default();
        if use_x {
            *sense.lane_mut(ModulationAxis::X, LaneKind::Velocity) = lane(10, 110, "curve");
            *sense.lane_mut(ModulationAxis::X, LaneKind::FilterCutoff) = lane(10, 110, "curve");
            *sense.lane_mut(ModulationAxis::X, LaneKind::FilterResonance) = lane(10, 110, "curve");
        } else {
            *sense.lane_mut(ModulationAxis::Y, LaneKind::Velocity) = lane(10, 110, "curve");
            *sense.lane_mut(ModulationAxis::Y, LaneKind::FilterCutoff) = lane(10, 110, "curve");
            *sense.lane_mut(ModulationAxis::Y, LaneKind::FilterResonance) = lane(10, 110, "curve");
        }
        let trigger = intent(2, 5);

        assert_eq!(
            velocity_from_intent(&trigger, LayerLanes::at_rest(&sense)),
            Some(expected)
        );
        assert_eq!(
            moved(&trigger, &sense),
            [
                ControlValue::Cutoff(expected),
                ControlValue::Resonance(expected)
            ]
        );
    }
}

#[test]
pub(crate) fn lane_offsets_ranges_and_disabled_lanes_keep_existing_behavior() {
    let mut shifted = lane(10, 110, "curve");
    shifted.grid_offset = 5;
    assert_eq!(value_from_lane(3, 8, &shifted), 10);
    assert_eq!(value_from_lane(2, 8, &shifted), 110);
    for index in 0..8 {
        assert!((10..=110).contains(&value_from_lane(index, 8, &shifted)));
    }

    let sense = NativeLinkLayer::default();
    let trigger = intent(3, 3);
    assert_eq!(
        velocity_from_intent(&trigger, LayerLanes::at_rest(&sense)),
        None
    );
    assert_eq!(moved(&trigger, &sense), []);
}

#[test]
pub(crate) fn link_binding_curve_accepts_only_named_lane_curves() {
    let mut link = NativeLinkLayer::default();
    assert!(apply_link_binding_value(
        &mut link,
        "x.velocity.curve",
        json!("curve")
    ));
    assert_eq!(
        link.lane(ModulationAxis::X, LaneKind::Velocity).curve,
        LaneCurve::Curve
    );
    assert!(!apply_link_binding_value(
        &mut link,
        "x.velocity.curve",
        json!("exp")
    ));
    assert_eq!(
        link.lane(ModulationAxis::X, LaneKind::Velocity).curve,
        LaneCurve::Curve
    );
}

#[test]
pub(crate) fn config_schema_rejects_invalid_lane_curve_without_mutating_state() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    let mut payload = runner.config_payload();
    payload["runtimeConfig"]["layers"][0]["link"]["x"]["velocity"]["curve"] = json!("exp");

    assert_rejected_without_byte_changes(&mut runner, payload);
}

#[test]
pub(crate) fn a_bend_lane_sends_its_value_as_a_14_bit_pitch_bend_with_64_as_no_bend() {
    let mut sense = NativeLinkLayer::default();
    *sense.lane_mut(ModulationAxis::X, LaneKind::Bend) = lane(0, 127, "linear");
    let bend = |sense: &NativeLinkLayer, x| match moved(&intent(x, 3), sense)[..] {
        [ControlValue::Bend(share)] => share,
        ref other => panic!("not one bend: {other:?}"),
    };
    assert_eq!(bend(&sense, 0), 0);
    assert_eq!(bend(&sense, 7), 16383);
    *sense.lane_mut(ModulationAxis::X, LaneKind::Bend) = lane(64, 64, "linear");
    assert_eq!(bend(&sense, 3), 8192);
    *sense.lane_mut(ModulationAxis::X, LaneKind::Bend) = lane(0, 0, "linear");
    *sense.lane_mut(ModulationAxis::Y, LaneKind::Bend) = lane(127, 127, "linear");
    assert_eq!(
        moved(&intent(0, 0), &sense),
        [ControlValue::Bend(bend_lane_position(63))],
        "both axes average into one bend"
    );
}

#[test]
pub(crate) fn x_and_y_lanes_of_a_kind_average_when_both_are_on() {
    let mut sense = NativeLinkLayer::default();
    *sense.lane_mut(ModulationAxis::X, LaneKind::FilterCutoff) = lane(20, 100, "linear");
    *sense.lane_mut(ModulationAxis::Y, LaneKind::FilterCutoff) = lane(0, 126, "linear");
    *sense.lane_mut(ModulationAxis::X, LaneKind::FilterResonance) = lane(10, 90, "linear");
    assert_eq!(
        moved(&intent(7, 7), &sense),
        [
            ControlValue::Cutoff((100 + 126) / 2),
            ControlValue::Resonance(90)
        ],
        "one Cutoff, not one per axis; one lane on sends its own value"
    );
}
