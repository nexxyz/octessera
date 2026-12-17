//! A tile's press at its layer's X/Y lanes: routing presses it here as the tile lights, and each
//! Arp turn presses it here again, so its stamp level, X/Y Velocity, the X/Y filter lanes, Play
//! Transpose and Vel Scale and Vel Curve follow live while its key is down.

use super::tile_hits::scale_velocity;
use super::{
    bend_share_from_intent, cc_events_from_intent, instrument_route, midi_event_channel,
    press_for_intent, push_control, velocity_from_intent, InstrumentRoute, InstrumentType,
    KeyEvent, KeyPress, RoutedMusicalEvents, Sound,
};
use crate::native_runner::instrument_runtime::BASE_TRIGGER_VELOCITY;
use crate::native_runner::{NativeInstrumentSlot, NativeLinkLayer};
use platform_core::{GlobalSoundConfig, TileTriggerIntent};

/// The tile a press came from, so it can sound again as its slot and the lanes play the tile
/// later.
#[derive(Clone, Debug, PartialEq)]
pub(in crate::native_runner) struct LaneSource {
    pub(in crate::native_runner) intent: TileTriggerIntent,
}

/// The press of `slot`'s key `note` from `intent`'s tile at `velocity`, remembering its tile;
/// None when the instrument plays nothing for it. `sense`'s X/Y Velocity, where it has one,
/// replaces `velocity`, scaled by the tile's stamp level as a Sampler or Drum level scales.
pub(in crate::native_runner) fn tile_press(
    instruments: &[NativeInstrumentSlot],
    intent: &TileTriggerIntent,
    (slot, note, velocity): (u8, u8, u8),
    transpose_offset: i8,
    sense: Option<&NativeLinkLayer>,
) -> Option<KeyPress> {
    let laned = sense.and_then(|sense| {
        let lane = velocity_from_intent(intent, sense)?;
        let level = sense.note_stamps.level_velocity_at(intent.x, intent.y);
        Some(level.map_or(lane, |level| scale_velocity(level, lane)))
    });
    let press = press_for_intent(
        instruments,
        intent,
        slot,
        note,
        laned.unwrap_or(velocity),
        transpose_offset,
    )?;
    Some(KeyPress {
        lane_source: Some(LaneSource {
            intent: intent.clone(),
        }),
        ..press
    })
}

/// Vel Curve and then Vel Scale on what `press` sounds, the last step before it plays.
pub(in crate::native_runner) fn shape_press_velocity(
    press: &mut KeyPress,
    shape: &GlobalSoundConfig,
) {
    match &mut press.sound {
        Sound::Audio { velocity, .. } | Sound::Midi { velocity, .. } => {
            *velocity = shape.shape_velocity(*velocity);
        }
        Sound::Drum(hit) | Sound::Sample(hit) => hit.velocity = shape.shape_velocity(hit.velocity),
    }
}

/// Shapes the velocity of each press in `routed`, as `shape_press_velocity` does.
pub(in crate::native_runner) fn shape_routed_velocities(
    routed: &mut RoutedMusicalEvents,
    shape: &GlobalSoundConfig,
) {
    for event in &mut routed.keys {
        if let KeyEvent::Press(press) = event {
            shape_press_velocity(press, shape);
        }
    }
}

/// Pushes the filter controls and the bend `sense`'s X/Y lanes send for `intent`'s tile on
/// `slot`, ahead of the press they ride with. A MIDI Drum, which never bends, an Off slot and a
/// slot that plays nothing get no bend.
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
        push_control(out, route, event, true);
    }
    let bends = !matches!(route, InstrumentRoute::Muted)
        && instruments
            .get(usize::from(slot))
            .is_some_and(|instrument| {
                !matches!(
                    instrument.kind,
                    InstrumentType::MidiDrum | InstrumentType::None
                )
            });
    if let Some(share) = bends
        .then(|| bend_share_from_intent(intent, sense))
        .flatten()
    {
        out.keys.push(KeyEvent::LaneBend { slot, share });
    }
}

/// `press` struck again from its tile now, as its slot and `sense` play the tile under
/// `transpose_offset` and `shape`: its stamp level, X/Y Velocity, channel, pad, Tune, Level and
/// MIDI Drum note and Duration as they are now; None when the slot plays nothing for the tile
/// now. A press from no tile, such as a MIDI keyboard key, comes back as it landed.
pub(in crate::native_runner) fn press_at_lanes(
    press: &KeyPress,
    instruments: &[NativeInstrumentSlot],
    sense: &NativeLinkLayer,
    transpose_offset: i8,
    shape: &GlobalSoundConfig,
) -> Option<KeyPress> {
    let Some(source) = &press.lane_source else {
        return Some(press.clone());
    };
    let intent = &source.intent;
    let velocity = sense
        .note_stamps
        .level_velocity_at(intent.x, intent.y)
        .unwrap_or(BASE_TRIGGER_VELOCITY);
    let mut again = tile_press(
        instruments,
        intent,
        (press.slot, press.pitch, velocity),
        transpose_offset,
        Some(sense),
    )?;
    shape_press_velocity(&mut again, shape);
    again.origin = press.origin;
    #[cfg(test)]
    {
        again.layer = press.layer;
    }
    Some(again)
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
