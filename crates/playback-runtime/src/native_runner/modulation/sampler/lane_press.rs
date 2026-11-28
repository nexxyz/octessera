//! A tile's press at its layer's X/Y lanes: routing presses it here as the tile lights, and an
//! Arp run presses it here again at each round, so X/Y Velocity and the X/Y filter lanes follow
//! live while its keys are down.

use super::{
    cc_events_from_intent, instrument_route, midi_event_channel, press_for_intent, push_control,
    velocity_from_intent, KeyEvent, KeyPress, RoutedMusicalEvents,
};
use crate::native_runner::{InstrumentType, NativeInstrumentSlot, NativeLinkLayer};
use platform_core::TileTriggerIntent;

/// The tile a press came from, with the velocity it landed with before and after the X/Y lanes
/// and its Play Transpose, so it can sound again as the lanes say later.
#[derive(Clone, Debug, PartialEq)]
pub(in crate::native_runner) struct LaneSource {
    pub(in crate::native_runner) intent: TileTriggerIntent,
    pub(in crate::native_runner) velocity: u8,
    pub(in crate::native_runner) laned: u8,
    pub(in crate::native_runner) transpose_offset: i8,
}

/// The press of `slot`'s key `note` from `intent`'s tile at `velocity`, or at `sense`'s X/Y
/// Velocity where it has one, remembering its tile; None when the instrument plays nothing for
/// it.
pub(in crate::native_runner) fn tile_press(
    instruments: &[NativeInstrumentSlot],
    intent: &TileTriggerIntent,
    (slot, note, velocity): (u8, u8, u8),
    transpose_offset: i8,
    sense: Option<&NativeLinkLayer>,
) -> Option<KeyPress> {
    let laned = sense
        .and_then(|sense| velocity_from_intent(intent, sense))
        .unwrap_or(velocity);
    let press = press_for_intent(instruments, intent, slot, note, laned, transpose_offset)?;
    Some(KeyPress {
        lane_source: Some(LaneSource {
            intent: intent.clone(),
            velocity,
            laned,
            transpose_offset,
        }),
        ..press
    })
}

/// Pushes the filter controls `sense`'s X/Y lanes send for `intent`'s tile on `slot`.
pub(in crate::native_runner) fn push_lane_controls(
    out: &mut RoutedMusicalEvents,
    instruments: &[NativeInstrumentSlot],
    intent: &TileTriggerIntent,
    slot: u8,
    sense: &NativeLinkLayer,
) {
    let route = instrument_route(instruments, slot);
    let channel = midi_event_channel(instruments, slot);
    for event in cc_events_from_intent(intent, sense, channel) {
        push_control(out, route, event);
    }
}

/// `press` struck again from its tile now: a Drum, Sampler or MIDI Drum pad as its slot and
/// `sense`'s X/Y Velocity play the tile now, a pitched key with its velocity moved where X/Y
/// Velocity has moved, since nothing else of its sound follows the tile; a press from no tile,
/// such as a MIDI keyboard key, as it landed.
pub(in crate::native_runner) fn press_at_lanes(
    press: &KeyPress,
    instruments: &[NativeInstrumentSlot],
    sense: &NativeLinkLayer,
) -> KeyPress {
    let Some(source) = &press.lane_source else {
        return press.clone();
    };
    let laned = velocity_from_intent(&source.intent, sense).unwrap_or(source.velocity);
    let pad = instruments
        .get(usize::from(press.slot))
        .is_some_and(|instrument| {
            matches!(
                instrument.kind,
                InstrumentType::Drum | InstrumentType::Sampler | InstrumentType::MidiDrum
            )
        });
    if laned == source.laned && !pad {
        return press.clone();
    }
    let again = tile_press(
        instruments,
        &source.intent,
        (press.slot, press.pitch, source.velocity),
        source.transpose_offset,
        Some(sense),
    );
    match again {
        Some(again) => KeyPress {
            sound: again.sound,
            ..press.clone()
        },
        None => press.clone(),
    }
}

/// The filter controls `press`'s tile sends at `sense`'s X/Y lanes now; none for a press from no
/// tile.
pub(in crate::native_runner) fn lane_controls(
    press: &KeyPress,
    instruments: &[NativeInstrumentSlot],
    sense: &NativeLinkLayer,
) -> Vec<KeyEvent> {
    let mut controls = RoutedMusicalEvents::default();
    if let Some(source) = &press.lane_source {
        push_lane_controls(
            &mut controls,
            instruments,
            &source.intent,
            press.slot,
            sense,
        );
    }
    controls.keys
}
