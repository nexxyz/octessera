//! A tile's press at its layer's Intensity and X/Y lanes: routing presses it here as the tile
//! lights, and each Arp turn presses it here again at the intensity its event took from Amount
//! and Offset when it was made, so its Intensity lanes, X/Y Velocity, the X/Y filter lanes,
//! Play Transpose and its instrument's Vel Scale and Vel Curve follow live while its key is down.

use super::intent_values::LaneInput;
use super::{
    bend_share_from_intent, cc_events_from_intent, instrument_route, midi_event_channel,
    press_on_pad, push_control, velocity_from_intent, InstrumentRoute, KeyEvent, KeyPress,
    RoutedMusicalEvents, Sound,
};
use crate::native_runner::instrument_runtime::BASE_TRIGGER_VELOCITY;
use crate::native_runner::pad::Pad;
use crate::native_runner::pad_hits::velocity_against_base;
use crate::native_runner::{NativeInstrumentSlot, NativeLinkLayer};
use platform_core::TileTriggerIntent;

/// The tile a press came from, so it can sound again as its slot and the lanes play the tile
/// later.
#[derive(Clone, Debug, PartialEq)]
pub(in crate::native_runner) struct LaneSource {
    pub(in crate::native_runner) intent: TileTriggerIntent,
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

/// Its instrument's Vel Curve and then Vel Scale on what `press` sounds, the last step before it
/// plays.
pub(in crate::native_runner) fn shape_press_velocity(
    press: &mut KeyPress,
    instruments: &[NativeInstrumentSlot],
) {
    let Some(instrument) = instruments.get(usize::from(press.slot)) else {
        return;
    };
    let shape = instrument.velocity_shape;
    match &mut press.sound {
        Sound::Audio { velocity, .. } | Sound::Midi { velocity, .. } => {
            *velocity = shape.apply(*velocity);
        }
        Sound::Drum(hit) | Sound::Sample(hit) => hit.velocity = shape.apply(hit.velocity),
    }
}

/// Shapes the velocity of each press in `routed`, as `shape_press_velocity` does.
pub(in crate::native_runner) fn shape_routed_velocities(
    routed: &mut RoutedMusicalEvents,
    instruments: &[NativeInstrumentSlot],
) {
    for event in &mut routed.keys {
        if let KeyEvent::Press(press) = event {
            shape_press_velocity(press, instruments);
        }
    }
}

/// Pushes the filter controls and the bend `sense`'s X/Y and Intensity lanes send for `input`
/// on `slot`, ahead of the press they ride with. A MIDI Drum, which never bends, an Off slot and
/// a slot that plays nothing get no bend.
pub(in crate::native_runner) fn push_lane_controls(
    out: &mut RoutedMusicalEvents,
    instruments: &[NativeInstrumentSlot],
    input: LaneInput,
    slot: u8,
    sense: &NativeLinkLayer,
) {
    let route = instrument_route(instruments, slot);
    let channel = midi_event_channel(instruments, slot);
    for event in cc_events_from_intent(input, sense, channel) {
        push_control(out, route, event, true);
    }
    let bends = !matches!(route, InstrumentRoute::Muted)
        && instruments
            .get(usize::from(slot))
            .is_some_and(|instrument| instrument.kind.can_bend());
    if let Some(share) = bends
        .then(|| bend_share_from_intent(input, sense))
        .flatten()
    {
        out.keys.push(KeyEvent::LaneBend { slot, share });
    }
}

/// `press` struck again from its tile now, as its slot and `sense` play the tile under
/// `transpose_offset`: its intensity, X/Y Velocity, channel, pad, Tune, Level, Vel Curve and Vel
/// Scale and MIDI Drum note and Duration as they are now; None when the slot plays nothing for the tile
/// now. A press from no tile, such as a MIDI keyboard key, comes back as it landed.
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
    shape_press_velocity(&mut again, instruments);
    again.origin = press.origin;
    #[cfg(test)]
    {
        again.layer = press.layer;
    }
    Some(again)
}

/// The filter controls `press`'s tile sends at `sense`'s X/Y and Intensity lanes now, a Notes In
/// key's at the Intensity lanes alone; none for a press from no tile or key.
pub(in crate::native_runner) fn lane_controls(
    press: &KeyPress,
    instruments: &[NativeInstrumentSlot],
    sense: &NativeLinkLayer,
) -> Vec<KeyEvent> {
    let mut controls = RoutedMusicalEvents::default();
    let input = match (&press.lane_source, press.keyboard) {
        (Some(source), _) => LaneInput::of_intent(&source.intent),
        (None, Some(velocity)) => LaneInput {
            tile: None,
            level: sense.intensity.level(velocity).max(1),
        },
        (None, None) => return controls.keys,
    };
    push_lane_controls(&mut controls, instruments, input, press.slot, sense);
    controls.keys
}
