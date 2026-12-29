use super::super::scan_lanes::scan_lane;
use super::super::NativeLinkLayer;
use crate::native_runner::held_keys::KeyRelease;
use crate::native_runner::key_sound::released_voice;
use crate::native_runner::link_events::{LinkEvent, LinkRelease};
use crate::native_runner::pad::Pad;
use crate::native_runner::{ArpMode, ScanMode};
use platform_core::{grid_index, MusicalEvent, TileTriggerIntent};

mod intent_values;
mod lane_press;
mod routed_events;

#[cfg(test)]
pub(in crate::native_runner) use intent_values::bend_lane_position;
#[cfg(test)]
pub(in crate::native_runner) use intent_values::value_from_lane;
pub(in crate::native_runner) use intent_values::{lane_values, velocity_from_intent, LaneInput};
use lane_press::{controls_at, tile_press, untiled_press};
pub(in crate::native_runner) use lane_press::{lane_controls, press_at_lanes};
pub(in crate::native_runner) use routed_events::RoutedMusicalEvents;

/// Routes tile events as a step of a layer does, for tests to look at their keys.
#[cfg(test)]
pub(in crate::native_runner) fn routed_tile_events(
    events: Vec<MusicalEvent>,
    intents: &[TileTriggerIntent],
    instruments: &[super::super::NativeInstrumentSlot],
    sense: Option<&NativeLinkLayer>,
    transpose: i8,
) -> RoutedMusicalEvents {
    let keys = route_tile_events(&events, intents, instruments, sense, transpose);
    RoutedMusicalEvents {
        keys: keys.into_iter().map(Into::into).collect(),
        ..RoutedMusicalEvents::default()
    }
}

#[cfg(test)]
pub(in crate::native_runner) fn sounded_tile_events(
    events: Vec<MusicalEvent>,
    intents: &[TileTriggerIntent],
    instruments: &[super::super::NativeInstrumentSlot],
    sense: Option<&NativeLinkLayer>,
) -> Vec<MusicalEvent> {
    let routed = routed_tile_events(events, intents, instruments, sense, 0).sounded(instruments);
    routed.audio.into_iter().chain(routed.midi).collect()
}

/// Routes a step's events: each note-on becomes a press of the key the event names and its tile's
/// pad, with what its instrument sounds for it now; each note-off a release of that key. A press
/// takes its Note Mode, Gate and Note Off when it lands. An event past the last of `intents`
/// names no tile and presses its key untransposed.
pub(in crate::native_runner) fn route_tile_events(
    events: &[MusicalEvent],
    intents: &[TileTriggerIntent],
    instruments: &[super::super::NativeInstrumentSlot],
    sense: Option<&NativeLinkLayer>,
    transpose: i8,
) -> Vec<LinkEvent> {
    let mut routed = Vec::with_capacity(events.len());
    for (index, event) in events.iter().enumerate() {
        let intent = intents.get(index);
        match *event {
            MusicalEvent::NoteOn {
                channel: slot,
                note,
                velocity,
                ..
            } => {
                let press = match intent {
                    Some(intent) => tile_press(
                        instruments,
                        intent,
                        (slot, note, velocity),
                        transpose,
                        sense,
                    ),
                    None => untiled_press(instruments, slot, note, velocity),
                };
                let Some(mut press) = press else {
                    continue;
                };
                if let Some(intent) = intent {
                    press.name_origin(tile_or_lane(sense, intent));
                    // The lane values ride with the press they come before; the Arp sends them
                    // with each of its turns instead.
                    if let Some(sense) = sense.filter(|sense| sense.arp.mode == ArpMode::None) {
                        let input = LaneInput::of_intent(intent);
                        routed.extend(controls_at(input, slot, instruments, sense));
                    }
                }
                routed.push(LinkEvent::Press(press));
            }
            MusicalEvent::NoteOff {
                channel: slot,
                note,
            } => {
                let pad = intent.map(|intent| Pad::of_tile(intent.x, intent.y));
                let key = KeyRelease { slot, note, pad };
                if let Some(voice) = released_voice(instruments, &key) {
                    routed.push(LinkEvent::Release(LinkRelease {
                        key,
                        voice,
                        tile: intent.map(|intent| tile_or_lane(sense, intent)),
                        finger: None,
                    }));
                }
            }
            MusicalEvent::Cc { .. } => {}
        }
    }
    routed
}

/// The instrument slot an event goes to.
pub(in crate::native_runner) fn event_channel(event: &MusicalEvent) -> u8 {
    match event {
        MusicalEvent::NoteOn { channel, .. }
        | MusicalEvent::NoteOff { channel, .. }
        | MusicalEvent::Cc { channel, .. } => *channel,
    }
}

/// Where a press or release came from, so a tile's Off can drop that tile's presses still waiting:
/// its tile, or on a scan its lane, since a scan's Off comes from the lane's next tile.
fn tile_or_lane(sense: Option<&NativeLinkLayer>, intent: &TileTriggerIntent) -> u8 {
    match sense {
        Some(sense) if sense.scan_mode == ScanMode::Scanning => scan_lane(sense, intent) as u8,
        _ => grid_index(intent.x, intent.y) as u8,
    }
}
