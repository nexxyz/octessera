//! A tile's press at its layer's value lanes: routing presses it here as the tile
//! lights, and each Arp turn presses it here again at the intensity its event took from Amount
//! and Offset when it was made, so its Intensity lanes, X/Y Velocity, the X/Y filter lanes,
//! Play Transpose and its instrument's Vel Scale and Vel Curve follow live while its key is down.

use super::{lane_values, velocity_from_intent, LayerLanes, TilePlace};
use crate::native_runner::held_keys::KeyPress;
use crate::native_runner::instrument_runtime::BASE_TRIGGER_VELOCITY;
use crate::native_runner::link_events::{LinkEvent, LinkPress};
use crate::native_runner::pad::Pad;
use crate::native_runner::pad_hits::velocity_against_base;
use crate::native_runner::player::Player;
use crate::native_runner::slot_control::SlotControl;
use platform_core::TileTriggerIntent;

/// The press of `slot`'s key `note` from `intent`'s tile at `velocity`, remembering its tile.
/// On `lanes` its X/Y or a wheel's Velocity, where it has one, replaces `velocity`, and the tile's intensity
/// through its Intensity lanes scales either against the base velocity.
pub(super) fn tile_press(
    intent: &TileTriggerIntent,
    (slot, note, velocity): (u8, u8, u8),
    transpose: i8,
    lanes: Option<LayerLanes<'_>>,
) -> LinkPress {
    LinkPress {
        key: tile_key(intent, (slot, note, velocity), transpose, lanes),
        intent: intent.clone(),
        live_tile: None,
        arp_gap: None,
    }
}

fn tile_key(
    intent: &TileTriggerIntent,
    (slot, note, velocity): (u8, u8, u8),
    transpose: i8,
    lanes: Option<LayerLanes<'_>>,
) -> KeyPress {
    KeyPress {
        slot,
        note,
        pad: Pad::of_tile(intent.x, intent.y),
        velocity: lanes.map_or(velocity, |lanes| laned_velocity(intent, velocity, lanes)),
        transpose,
        shift: 0,
        length_ms: None,
        player: Player::default(),
        turn: None,
    }
}

/// The velocity `intent`'s tile plays at on `lanes`: its X/Y or wheel Velocity lane's, or without one its
/// row's `velocity`, scaled against the base velocity by the one the intensity its mapping gave
/// it, at least 1, plays at, so at the default intensity both play as they come.
fn laned_velocity(intent: &TileTriggerIntent, velocity: u8, lanes: LayerLanes<'_>) -> u8 {
    velocity_against_base(
        velocity_from_intent(intent, lanes).unwrap_or(velocity),
        lanes.link.intensity_velocity(intent.intensity.max(1)),
    )
}

/// What `lanes` move on `slot` for `tile`, ahead of the press they ride with.
pub(in crate::native_runner) fn controls_at(
    tile: TilePlace,
    slot: u8,
    lanes: LayerLanes<'_>,
) -> impl Iterator<Item = LinkEvent> {
    lane_values(Some(tile), lanes).map(move |value| LinkEvent::Control(SlotControl { slot, value }))
}

/// `press` struck again from its tile now, as `lanes` play the tile under `transpose`: its
/// intensity and X/Y Velocity as they are now.
pub(in crate::native_runner) fn press_at_lanes(
    press: &LinkPress,
    lanes: LayerLanes<'_>,
    transpose: i8,
) -> KeyPress {
    let from = (press.key.slot, press.key.note, BASE_TRIGGER_VELOCITY);
    KeyPress {
        player: press.key.player.arp_turn(),
        ..tile_key(&press.intent, from, transpose, Some(lanes))
    }
}

/// What `press`'s tile moves on its slot at `lanes` now.
pub(in crate::native_runner) fn lane_controls(
    press: &LinkPress,
    lanes: LayerLanes<'_>,
) -> impl Iterator<Item = LinkEvent> {
    controls_at(TilePlace::of_intent(&press.intent), press.key.slot, lanes)
}
