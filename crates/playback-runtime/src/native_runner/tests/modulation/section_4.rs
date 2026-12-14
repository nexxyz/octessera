use super::*;
use crate::native_runner::link_fields::apply_link_binding_value;
use crate::native_runner::modulation::sampler::{
    bend_lane_position, cc_events_from_intent, value_from_lane, velocity_from_intent,
};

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
    }
}

fn cc_value(events: &[MusicalEvent], controller: u8) -> u8 {
    events
        .iter()
        .find_map(|event| match event {
            MusicalEvent::Cc {
                controller: event_controller,
                value,
                ..
            } if *event_controller == controller => Some(*value),
            _ => None,
        })
        .expect("lane CC")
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
            sense.x.velocity = lane(10, 110, "curve");
            sense.x.filter_cutoff = lane(10, 110, "curve");
            sense.x.filter_resonance = lane(10, 110, "curve");
        } else {
            sense.y.velocity = lane(10, 110, "curve");
            sense.y.filter_cutoff = lane(10, 110, "curve");
            sense.y.filter_resonance = lane(10, 110, "curve");
        }
        let trigger = intent(2, 5);

        assert_eq!(velocity_from_intent(&trigger, &sense), Some(expected));
        let events = cc_events_from_intent(&trigger, &sense, 2, None);
        assert_eq!(events.len(), 2);
        assert_eq!(cc_value(&events, 74), expected);
        assert_eq!(cc_value(&events, 71), expected);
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
    assert_eq!(velocity_from_intent(&trigger, &sense), None);
    assert!(cc_events_from_intent(&trigger, &sense, 2, None).is_empty());
}

#[test]
pub(crate) fn link_binding_curve_accepts_only_named_lane_curves() {
    let mut link = NativeLinkLayer::default();
    assert!(apply_link_binding_value(
        &mut link,
        "x.velocity.curve",
        json!("curve")
    ));
    assert_eq!(link.x.velocity.curve, LaneCurve::Curve);
    assert!(!apply_link_binding_value(
        &mut link,
        "x.velocity.curve",
        json!("exp")
    ));
    assert_eq!(link.x.velocity.curve, LaneCurve::Curve);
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
    sense.x.bend = lane(0, 127, "linear");
    let bend = |sense: &NativeLinkLayer, x| {
        let events = cc_events_from_intent(&intent(x, 3), sense, 2, None);
        assert_eq!(events.len(), 2);
        (u16::from(cc_value(&events, 128)) << 7) | u16::from(cc_value(&events, 129))
    };
    assert_eq!(bend(&sense, 0), 0);
    assert_eq!(bend(&sense, 7), 16383);
    sense.x.bend = lane(64, 64, "linear");
    assert_eq!(bend(&sense, 3), 8192);
    sense.x.bend = lane(0, 0, "linear");
    sense.y.bend = lane(127, 127, "linear");
    let events = cc_events_from_intent(&intent(0, 0), &sense, 2, None);
    assert_eq!(events.len(), 2, "both axes average into one bend");
    assert_eq!(
        (u16::from(cc_value(&events, 128)) << 7) | u16::from(cc_value(&events, 129)),
        bend_lane_position(63)
    );
}

#[test]
pub(crate) fn a_bend_lane_at_bend_range_0_mirrors_center_so_external_gear_does_not_bend() {
    let mut sense = NativeLinkLayer::default();
    sense.x.bend = lane(127, 127, "linear");
    use realtime_engine::synth::{BEND_LSB, BEND_MSB, MIRROR_BEND_LSB, MIRROR_BEND_MSB};
    let pair = |range, msb, lsb| {
        let events = cc_events_from_intent(&intent(0, 3), &sense, 2, Some(range));
        (u16::from(cc_value(&events, msb)) << 7) | u16::from(cc_value(&events, lsb))
    };
    assert_eq!(pair(0, MIRROR_BEND_MSB, MIRROR_BEND_LSB), 8192);
    assert_eq!(pair(0, BEND_MSB, BEND_LSB), 8192);
    assert_eq!(pair(2, MIRROR_BEND_MSB, MIRROR_BEND_LSB), 16383);
}

#[test]
pub(crate) fn x_and_y_lanes_of_a_kind_average_when_both_are_on() {
    let mut sense = NativeLinkLayer::default();
    sense.x.filter_cutoff = lane(20, 100, "linear");
    sense.y.filter_cutoff = lane(0, 126, "linear");
    sense.x.filter_resonance = lane(10, 90, "linear");
    let events = cc_events_from_intent(&intent(7, 7), &sense, 2, None);
    let cutoffs = events
        .iter()
        .filter(|event| matches!(event, MusicalEvent::Cc { controller: 74, .. }))
        .count();
    assert_eq!(cutoffs, 1, "one CC 74, not one per axis");
    assert_eq!(cc_value(&events, 74), (100 + 126) / 2);
    assert_eq!(cc_value(&events, 71), 90, "one lane on sends its own value");
}

#[test]
pub(crate) fn an_internal_slots_bend_lane_follows_its_bend_range_and_is_copied_to_midi_out() {
    use realtime_engine::synth::{bend_position, MIRROR_BEND_LSB, MIRROR_BEND_MSB};
    let mut sense = NativeLinkLayer::default();
    sense.x.bend = lane(127, 127, "linear");
    let events = cc_events_from_intent(&intent(0, 0), &sense, 2, Some(12));
    let pair =
        |msb, lsb| (u16::from(cc_value(&events, msb)) << 7) | u16::from(cc_value(&events, lsb));
    assert_eq!(pair(128, 129), bend_position(12.0 * 8191.0 / 8192.0));
    assert_eq!(pair(MIRROR_BEND_MSB, MIRROR_BEND_LSB), 16383);
    assert_eq!(events.len(), 4);
}
