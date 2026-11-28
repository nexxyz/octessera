//! A press played again at its layer's X/Y lanes as they are now: an Arp run builds each round's
//! presses here, so X/Y Velocity and the X/Y filter lanes follow live while its keys are down.

use super::super::super::{NativeInstrumentSlot, NativeLinkLayer};
use super::{
    cc_events_from_intent, instrument_route, midi_event_channel, press_for_intent, push_control,
    velocity_from_intent, KeyEvent, KeyPress, RoutedMusicalEvents,
};
use platform_core::TileTriggerIntent;

/// The tile a press came from, with the velocity and Play Transpose it landed with before the
/// X/Y lanes, so it can sound again as the lanes say later.
#[derive(Clone, Debug, PartialEq)]
pub(in crate::native_runner) struct LaneSource {
    pub(in crate::native_runner) intent: TileTriggerIntent,
    pub(in crate::native_runner) velocity: u8,
    pub(in crate::native_runner) transpose_offset: i8,
}

/// `press` as `sense`'s X/Y lanes play its tile now, with the filter controls to send before it;
/// a press from no tile, such as a MIDI keyboard key, as it landed and with none.
pub(in crate::native_runner) fn press_at_lanes(
    press: &KeyPress,
    instruments: &[NativeInstrumentSlot],
    sense: &NativeLinkLayer,
) -> (KeyPress, Vec<KeyEvent>) {
    let Some(source) = &press.lane_source else {
        return (press.clone(), Vec::new());
    };
    let velocity = velocity_from_intent(&source.intent, sense).unwrap_or(source.velocity);
    let sound = press_for_intent(
        instruments,
        &source.intent,
        press.slot,
        press.pitch,
        velocity,
        source.transpose_offset,
    )
    .map_or_else(|| press.sound.clone(), |again| again.sound);
    let mut controls = RoutedMusicalEvents::default();
    let route = instrument_route(instruments, press.slot);
    let channel = midi_event_channel(instruments, press.slot);
    for event in cc_events_from_intent(&source.intent, sense, channel) {
        push_control(&mut controls, route, event);
    }
    (
        KeyPress {
            sound,
            ..press.clone()
        },
        controls.keys,
    )
}
