#[cfg(test)]
use super::super::NativeLinkLayer;
use crate::native_runner::held_keys::KeyRelease;
use crate::native_runner::link_events::{LinkEvent, LinkRelease};
use crate::native_runner::pad::Pad;
use crate::native_runner::ArpMode;
use platform_core::{MusicalEvent, TileTriggerIntent};

mod intent_values;
mod lane_press;
mod routed_events;

#[cfg(test)]
pub(in crate::native_runner) use intent_values::bend_lane_position;
#[cfg(test)]
pub(in crate::native_runner) use intent_values::value_from_lane;
pub(in crate::native_runner) use intent_values::{
    lane_average, lane_values, velocity_from_intent, wheel_bend, LayerLanes, TilePlace,
    INTENSITY_LEVELS,
};
use lane_press::{controls_at, tile_press};
pub(in crate::native_runner) use lane_press::{lane_controls, press_at_lanes};
pub(in crate::native_runner) use routed_events::RoutedMusicalEvents;

/// Routes tile events as a step of a layer does, for tests to look at their keys as they land on
/// `instruments`.
#[cfg(test)]
pub(in crate::native_runner) fn routed_tile_events(
    events: Vec<MusicalEvent>,
    intents: &[TileTriggerIntent],
    instruments: &[super::super::NativeInstrumentSlot],
    sense: Option<&NativeLinkLayer>,
    transpose: i8,
) -> RoutedMusicalEvents {
    let lanes = sense.map(LayerLanes::at_rest);
    let routed = route_tile_events(&events, intents, lanes, transpose);
    let mut keys = routed.into_iter().map(Into::into).collect();
    crate::native_runner::key_sound::land_keys_on(instruments, 0, &mut keys);
    RoutedMusicalEvents {
        keys,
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

/// Routes a step's events, each from its tile in `intents`: each note-on becomes a press of the key
/// the event names and its tile's pad, each note-off a release of that key, whatever its instrument
/// makes of them as they land.
pub(in crate::native_runner) fn route_tile_events(
    events: &[MusicalEvent],
    intents: &[TileTriggerIntent],
    lanes: Option<LayerLanes<'_>>,
    transpose: i8,
) -> Vec<LinkEvent> {
    let mut routed = Vec::with_capacity(events.len());
    for (event, intent) in events.iter().zip(intents) {
        match *event {
            MusicalEvent::NoteOn {
                channel: slot,
                note,
                velocity,
                ..
            } => {
                // The lane values ride with the press they come before; the Arp sends them
                // with each of its turns instead.
                if let Some(lanes) = lanes.filter(|lanes| lanes.link.arp.mode == ArpMode::None) {
                    let tile = TilePlace::of_intent(intent);
                    routed.extend(controls_at(tile, slot, lanes));
                }
                let press = tile_press(intent, (slot, note, velocity), transpose, lanes);
                routed.push(LinkEvent::Press(press));
            }
            MusicalEvent::NoteOff {
                channel: slot,
                note,
            } => {
                let pad = Pad::of_tile(intent.x, intent.y);
                routed.push(LinkEvent::Release(LinkRelease {
                    key: KeyRelease {
                        slot,
                        note,
                        pad,
                        live: false,
                    },
                    live_tile: None,
                }));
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
