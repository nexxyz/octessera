use super::super::super::{LaneCurve, NativeLinkLayer, NativeValueLane, GRID_HEIGHT, GRID_WIDTH};
use platform_core::{MusicalEvent, TileTriggerIntent};
use realtime_engine::synth::{bend_position, BEND_LSB, BEND_MSB, MIRROR_BEND_LSB, MIRROR_BEND_MSB};

pub(in crate::native_runner) fn cc_events_from_intent(
    intent: &TileTriggerIntent,
    sense: &NativeLinkLayer,
    channel: u8,
    internal_bend_range: Option<u8>,
) -> Vec<MusicalEvent> {
    let mut events = Vec::new();
    let channel = channel.min(15);
    let lanes = |x: &NativeValueLane, y: &NativeValueLane| lane_average(intent, x, y);
    for (controller, value) in [
        (74, lanes(&sense.x.filter_cutoff, &sense.y.filter_cutoff)),
        (
            71,
            lanes(&sense.x.filter_resonance, &sense.y.filter_resonance),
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
    if let Some(value) = lanes(&sense.x.bend, &sense.y.bend) {
        let share = bend_lane_position(value);
        let (position, controllers) = match internal_bend_range {
            Some(range) => {
                let fraction = crate::native_runner::slot_bend::fraction(share);
                let mirrored = if range == 0 {
                    bend_lane_position(64)
                } else {
                    share
                };
                (
                    bend_position(fraction * f32::from(range)),
                    vec![
                        (BEND_MSB, BEND_LSB, None),
                        (MIRROR_BEND_MSB, MIRROR_BEND_LSB, Some(mirrored)),
                    ],
                )
            }
            None => (share, vec![(BEND_MSB, BEND_LSB, None)]),
        };
        for (msb, lsb, own) in controllers {
            let position = own.unwrap_or(position);
            for (controller, value) in
                [(msb, (position >> 7) as u8), (lsb, (position & 0x7F) as u8)]
            {
                events.push(MusicalEvent::Cc {
                    channel,
                    controller,
                    value,
                });
            }
        }
    }
    events
}

/// The value of an X and a Y lane of one kind: the enabled one, or their average when both are.
fn lane_average(
    intent: &TileTriggerIntent,
    x: &NativeValueLane,
    y: &NativeValueLane,
) -> Option<u8> {
    let x = x
        .enabled
        .then(|| u16::from(value_from_lane(intent.x, GRID_WIDTH, x)));
    let y = y
        .enabled
        .then(|| u16::from(value_from_lane(intent.y, GRID_HEIGHT, y)));
    match (x, y) {
        (Some(x), Some(y)) => Some(((x + y) / 2) as u8),
        (Some(value), None) | (None, Some(value)) => Some(value as u8),
        (None, None) => None,
    }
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
