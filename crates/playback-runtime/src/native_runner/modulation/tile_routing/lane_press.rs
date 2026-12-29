//! A tile's press at its layer's Intensity and X/Y lanes: routing presses it here as the tile
//! lights, and each Arp turn presses it here again at the intensity its event took from Amount
//! and Offset when it was made, so its Intensity lanes, X/Y Velocity, the X/Y filter lanes,
//! Play Transpose and its instrument's Vel Scale and Vel Curve follow live while its key is down.

use super::intent_values::LaneInput;
use super::{lane_values, velocity_from_intent};
use crate::native_runner::held_keys::{KeyPress, Sound};
use crate::native_runner::instrument_runtime::BASE_TRIGGER_VELOCITY;
use crate::native_runner::key_sound::sound_of;
use crate::native_runner::link_events::{LinkEvent, LinkPress, PressSource};
use crate::native_runner::pad::Pad;
use crate::native_runner::pad_hits::velocity_against_base;
use crate::native_runner::player::Player;
use crate::native_runner::slot_control::SlotControl;
use crate::native_runner::{NativeInstrumentSlot, NativeLinkLayer};
use platform_core::TileTriggerIntent;

/// The press of `slot`'s key `note` from `intent`'s tile at `velocity`, remembering its tile;
/// None when the instrument plays nothing for it.
/// On `sense` its X/Y Velocity, where it has one, replaces `velocity`, and the tile's intensity
/// through its Intensity lanes scales either against the base velocity.
pub(super) fn tile_press(
    instruments: &[NativeInstrumentSlot],
    intent: &TileTriggerIntent,
    (slot, note, velocity): (u8, u8, u8),
    transpose: i8,
    sense: Option<&NativeLinkLayer>,
) -> Option<LinkPress> {
    let key = tile_key(intent, (slot, note, velocity), transpose, sense);
    Some(LinkPress {
        key,
        sound: sound_of(instruments, &key)?,
        source: PressSource::Tile(intent.clone()),
        origin: None,
        finger: None,
        arp_gap: None,
    })
}

/// The press of `slot`'s key `note` from an event that names no tile, and so no pad.
pub(super) fn untiled_press(
    instruments: &[NativeInstrumentSlot],
    slot: u8,
    note: u8,
    velocity: u8,
) -> Option<LinkPress> {
    let key = KeyPress {
        slot,
        note,
        pad: None,
        velocity,
        transpose: 0,
        length_ms: None,
        holds: false,
        player: Player::default(),
    };
    Some(LinkPress {
        key,
        sound: sound_of(instruments, &key)?,
        source: PressSource::Event,
        origin: None,
        finger: None,
        arp_gap: None,
    })
}

fn tile_key(
    intent: &TileTriggerIntent,
    (slot, note, velocity): (u8, u8, u8),
    transpose: i8,
    sense: Option<&NativeLinkLayer>,
) -> KeyPress {
    KeyPress {
        slot,
        note,
        pad: Some(Pad::of_tile(intent.x, intent.y)),
        velocity: sense.map_or(velocity, |sense| laned_velocity(intent, velocity, sense)),
        transpose,
        length_ms: None,
        holds: false,
        player: Player::default(),
    }
}

/// The velocity `intent`'s tile plays at on `sense`: its X/Y Velocity lane's, or without one its
/// row's `velocity`, scaled against the base velocity by the one the intensity its mapping gave
/// it, at least 1, plays at, so at the default intensity both play as they come.
fn laned_velocity(intent: &TileTriggerIntent, velocity: u8, sense: &NativeLinkLayer) -> u8 {
    velocity_against_base(
        velocity_from_intent(intent, sense).unwrap_or(velocity),
        sense.intensity.velocity(intent.intensity.max(1)),
    )
}

/// What `sense`'s X/Y and Intensity lanes move on `slot` for `input`, ahead of the press they ride
/// with, but for what the slot has no use for.
pub(in crate::native_runner) fn controls_at<'a>(
    input: LaneInput,
    slot: u8,
    instruments: &'a [NativeInstrumentSlot],
    sense: &NativeLinkLayer,
) -> impl Iterator<Item = LinkEvent> + 'a {
    lane_values(input, sense).filter_map(move |value| {
        let control = SlotControl { slot, value };
        let place = control.place(instruments)?;
        Some(LinkEvent::Control(control, place))
    })
}

/// `press` struck again from its tile now, as its slot and `sense` play the tile under
/// `transpose_offset`: its intensity, X/Y Velocity, channel, pad, Tune, Level, Vel Curve and Vel
/// Scale and MIDI Drum note and Duration as they are now; None when the slot plays nothing for the
/// tile now. A press from no tile, such as a MIDI keyboard key, comes back as it landed.
pub(in crate::native_runner) fn press_at_lanes(
    press: &LinkPress,
    instruments: &[NativeInstrumentSlot],
    sense: &NativeLinkLayer,
    transpose: i8,
) -> Option<(KeyPress, Sound)> {
    let PressSource::Tile(intent) = &press.source else {
        return Some((press.key, press.sound.clone()));
    };
    let from = (press.key.slot, press.key.note, BASE_TRIGGER_VELOCITY);
    let key = KeyPress {
        player: press.key.player.arp_turn(),
        ..tile_key(intent, from, transpose, Some(sense))
    };
    Some((key, sound_of(instruments, &key)?))
}

/// What `press`'s tile moves on its slot at `sense`'s X/Y and Intensity lanes now, a Notes In key at
/// the Intensity lanes alone; nothing for a press from no tile or key.
pub(in crate::native_runner) fn lane_controls<'a>(
    press: &LinkPress,
    instruments: &'a [NativeInstrumentSlot],
    sense: &'a NativeLinkLayer,
) -> impl Iterator<Item = LinkEvent> + 'a {
    let input = match &press.source {
        PressSource::Tile(intent) => Some(LaneInput::of_intent(intent)),
        PressSource::Keyboard(velocity) => Some(LaneInput {
            tile: None,
            level: sense.intensity.level(*velocity).max(1),
        }),
        PressSource::Event => None,
    };
    let slot = press.key.slot;
    input
        .into_iter()
        .flat_map(move |input| controls_at(input, slot, instruments, sense))
}
