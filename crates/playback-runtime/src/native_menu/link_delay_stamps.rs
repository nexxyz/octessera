//! Link > Lx > Delay Stamps: each stamp's Delay and Retrig, and Map Stamp Grid.

use super::{
    action_item, group, number_item, wire_enum_item, NativeMenuAction, NativeMenuItem,
    PlatformAction,
};
use crate::native_runner::{DelayStamp, NativeLinkLayer, MAX_RETRIGGER_COUNT};
use crate::timing_units::LinkDelay;

/// A stamp's group row shows its values, `Stamp 2  d1/4 r3`, its Retrig left out when off
/// (`Stamp 1  d0`), so the page reads at a glance.
pub(crate) fn delay_stamp_group_label(stamp: usize, timing: &DelayStamp) -> String {
    let label = format!("Stamp {}  d{}", stamp + 1, timing.delay.wire_name());
    match timing.retrigger_count {
        0 => label,
        count => format!("{label} r{count}"),
    }
}

/// Link > Lx > Delay Stamps: each stamp's Delay and Retrig, and the grid assign mode that paints
/// them on tiles.
pub(super) fn delay_stamps_group(
    index: usize,
    prefix: &str,
    sense: &NativeLinkLayer,
) -> NativeMenuItem {
    let mut children = sense
        .delay_stamps
        .iter()
        .enumerate()
        .map(|(stamp, timing)| {
            let key = format!("{prefix}.delayStamps.{stamp}");
            group(
                delay_stamp_group_label(stamp, timing),
                vec![
                    wire_enum_item(
                        "Delay",
                        format!("{key}.delay"),
                        LinkDelay::ALL,
                        LinkDelay::wire_name,
                        timing.delay,
                    ),
                    number_item(
                        "Retrig",
                        format!("{key}.retriggerCount"),
                        i32::from(timing.retrigger_count),
                        0,
                        i32::from(MAX_RETRIGGER_COUNT),
                        1,
                    ),
                ],
            )
        })
        .collect::<Vec<_>>();
    children.push(action_item(
        "Map Stamp Grid",
        format!("{prefix}.delayStamps.map"),
        NativeMenuAction::PlatformEffect(PlatformAction::DelayStampAssign(index)),
    ));
    group("Delay Stamps", children)
}
