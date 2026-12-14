use super::super::super::{LaneCurve, NativeLinkLayer, NativeValueLane, GRID_HEIGHT, GRID_WIDTH};
use platform_core::{MusicalEvent, TileTriggerIntent};
use realtime_engine::synth::{BEND_LSB, BEND_MSB};

pub(in crate::native_runner) fn cc_events_from_intent(
    intent: &TileTriggerIntent,
    sense: &NativeLinkLayer,
    channel: u8,
) -> Vec<MusicalEvent> {
    let mut events = Vec::new();
    push_lane_cc(
        &mut events,
        &sense.x.filter_cutoff,
        intent.x,
        GRID_WIDTH,
        channel,
        74,
    );
    push_lane_cc(
        &mut events,
        &sense.y.filter_cutoff,
        intent.y,
        GRID_HEIGHT,
        channel,
        74,
    );
    push_lane_cc(
        &mut events,
        &sense.x.filter_resonance,
        intent.x,
        GRID_WIDTH,
        channel,
        71,
    );
    push_lane_cc(
        &mut events,
        &sense.y.filter_resonance,
        intent.y,
        GRID_HEIGHT,
        channel,
        71,
    );
    push_lane_bend(&mut events, &sense.x.bend, intent.x, GRID_WIDTH, channel);
    push_lane_bend(&mut events, &sense.y.bend, intent.y, GRID_HEIGHT, channel);
    events
}

/// A Bend lane's value as the slot's pitch bend: 64 is no bend, 0 and 127 the ends of its range.
fn push_lane_bend(
    events: &mut Vec<MusicalEvent>,
    lane: &NativeValueLane,
    index: usize,
    size: usize,
    channel: u8,
) {
    if !lane.enabled {
        return;
    }
    let value = value_from_lane(index, size, lane);
    let position = if value <= 64 {
        u32::from(value) * 128
    } else {
        8192 + (u32::from(value) - 64) * 8191 / 63
    };
    for (controller, value) in [
        (BEND_MSB, (position >> 7) as u8),
        (BEND_LSB, (position & 0x7F) as u8),
    ] {
        events.push(MusicalEvent::Cc {
            channel: channel.min(15),
            controller,
            value,
        });
    }
}

fn push_lane_cc(
    events: &mut Vec<MusicalEvent>,
    lane: &NativeValueLane,
    index: usize,
    size: usize,
    channel: u8,
    controller: u8,
) {
    if !lane.enabled {
        return;
    }
    events.push(MusicalEvent::Cc {
        channel: channel.min(15),
        controller,
        value: value_from_lane(index, size, lane),
    });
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
