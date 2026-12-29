//! A tile's press at its layer's Intensity and X/Y lanes: routing presses it here as the tile
//! lights, and each Arp turn presses it here again at the intensity its event took from Amount
//! and Offset when it was made, so its Intensity lanes, X/Y Velocity, the X/Y filter lanes,
//! Play Transpose and its instrument's Vel Scale and Vel Curve follow live while its key is down.

use super::intent_values::LaneInput;
use super::{lane_values, press_on_pad, velocity_from_intent, KeyEvent, KeyPress};
use crate::native_runner::instrument_runtime::BASE_TRIGGER_VELOCITY;
use crate::native_runner::live_keys::LiveFinger;
use crate::native_runner::pad::Pad;
use crate::native_runner::pad_hits::velocity_against_base;
use crate::native_runner::slot_control::SlotControl;
use crate::native_runner::{NativeInstrumentSlot, NativeLinkLayer};
use platform_core::TileTriggerIntent;

/// The tile a press came from, so it can sound again as its slot and the lanes play the tile
/// later, and the finger that holds it live, if one does.
#[derive(Clone, Debug, PartialEq)]
pub(in crate::native_runner) struct LaneSource {
    pub(in crate::native_runner) intent: TileTriggerIntent,
    pub(in crate::native_runner) finger: Option<LiveFinger>,
}

/// The press of `slot`'s key `note` from `intent`'s tile at `velocity`, remembering its tile;
/// None when the instrument plays nothing for it.
/// On `sense` its X/Y Velocity, where it has one, replaces `velocity`, and the tile's intensity
/// through its Intensity lanes scales either against the base velocity.
pub(in crate::native_runner) fn tile_press(
    instruments: &[NativeInstrumentSlot],
    intent: &TileTriggerIntent,
    (slot, note, velocity): (u8, u8, u8),
    transpose_offset: i8,
    sense: Option<&NativeLinkLayer>,
) -> Option<KeyPress> {
    let velocity = match sense {
        Some(sense) => laned_velocity(intent, velocity, sense),
        None => velocity,
    };
    let pad = Pad::of_tile(intent.x, intent.y);
    let press = press_on_pad(instruments, pad, slot, note, velocity, transpose_offset)?;
    Some(KeyPress {
        lane_source: Some(LaneSource {
            intent: intent.clone(),
            finger: None,
        }),
        ..press
    })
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
) -> impl Iterator<Item = KeyEvent> + 'a {
    lane_values(input, sense).filter_map(move |value| {
        let control = SlotControl { slot, value };
        let place = control.place(instruments)?;
        Some(KeyEvent::Control(control, place))
    })
}

/// `press` struck again from its tile now, as its slot and `sense` play the tile under
/// `transpose_offset`: its intensity, X/Y Velocity, channel, pad, Tune, Level, Vel Curve and Vel
/// Scale and MIDI Drum note and Duration as they are now; None when the slot plays nothing for the
/// tile now. A press from no tile, such as a MIDI keyboard key, comes back as it landed.
pub(in crate::native_runner) fn press_at_lanes(
    press: &KeyPress,
    instruments: &[NativeInstrumentSlot],
    sense: &NativeLinkLayer,
    transpose_offset: i8,
) -> Option<KeyPress> {
    let Some(source) = &press.lane_source else {
        return Some(press.clone());
    };
    let intent = &source.intent;
    let mut again = tile_press(
        instruments,
        intent,
        (press.slot, press.pitch, BASE_TRIGGER_VELOCITY),
        transpose_offset,
        Some(sense),
    )?;
    again.origin = press.origin;
    again.layer = press.layer;
    Some(again)
}

/// What `press`'s tile moves on its slot at `sense`'s X/Y and Intensity lanes now, a Notes In key at
/// the Intensity lanes alone; nothing for a press from no tile or key.
pub(in crate::native_runner) fn lane_controls<'a>(
    press: &KeyPress,
    instruments: &'a [NativeInstrumentSlot],
    sense: &'a NativeLinkLayer,
) -> impl Iterator<Item = KeyEvent> + 'a {
    let input = match (&press.lane_source, press.keyboard) {
        (Some(source), _) => Some(LaneInput::of_intent(&source.intent)),
        (None, Some(velocity)) => Some(LaneInput {
            tile: None,
            level: sense.intensity.level(velocity).max(1),
        }),
        (None, None) => None,
    };
    let slot = press.slot;
    input
        .into_iter()
        .flat_map(move |input| controls_at(input, slot, instruments, sense))
}
