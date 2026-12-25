use super::super::NativeLinkLayer;
use crate::native_runner::held_keys::{KeyEvent, KeyPress, Sound};
use crate::native_runner::pad::Pad;
use crate::native_runner::pad_hits::{
    drum_pad_hit, pad_assignment, sampler_pad_hit, velocity_against_base,
};
use crate::native_runner::{ArpMode, InstrumentType};
use platform_core::{MusicalEvent, NoteBehavior, TileTriggerIntent};

mod event_route;
mod intent_values;
mod key_origin;
mod lane_press;
mod routed_events;

pub(in crate::native_runner) use event_route::event_channel;
use event_route::{instrument_route, push_control, route_event_without_intent, set_event_channel};
pub(super) use event_route::{midi_event_channel, InstrumentRoute};
#[cfg(test)]
pub(in crate::native_runner) use intent_values::bend_lane_position;
#[cfg(test)]
pub(in crate::native_runner) use intent_values::value_from_lane;
pub(in crate::native_runner) use intent_values::{
    bend_share_from_intent, cc_events_from_intent, velocity_from_intent, LaneInput,
};
pub(in crate::native_runner) use lane_press::push_lane_controls;
use lane_press::tile_press;
pub(in crate::native_runner) use lane_press::{lane_controls, press_at_lanes, LaneSource};
pub(in crate::native_runner) use routed_events::RoutedMusicalEvents;

#[cfg(test)]
pub(in crate::native_runner) fn sounded_tile_events(
    events: Vec<MusicalEvent>,
    intents: &[TileTriggerIntent],
    mapped_event_offset: usize,
    instruments: &[super::super::NativeInstrumentSlot],
    sense: Option<&NativeLinkLayer>,
) -> Vec<MusicalEvent> {
    let routed = route_tile_events(events, intents, mapped_event_offset, instruments, sense, 0)
        .sounded(instruments);
    routed.audio.into_iter().chain(routed.midi).collect()
}

/// Routes a step's events: each note-on becomes a press of the key the event names, sounding as
/// its instrument plays it now (Play Transpose, MIDI channel, Drum or Sampler pad); each note-off
/// a release of that key. A press takes its Note Mode and Gate when it lands.
pub(in crate::native_runner) fn route_tile_events(
    events: Vec<MusicalEvent>,
    intents: &[TileTriggerIntent],
    mapped_event_offset: usize,
    instruments: &[super::super::NativeInstrumentSlot],
    sense: Option<&NativeLinkLayer>,
    transpose_offset: i8,
) -> RoutedMusicalEvents {
    let mut routed = RoutedMusicalEvents {
        keys: Vec::with_capacity(events.len()),
        ..RoutedMusicalEvents::default()
    };
    for event in events.iter().take(mapped_event_offset) {
        route_event_without_intent(event.clone(), instruments, &mut routed);
    }
    for (intent_index, event) in events.iter().skip(mapped_event_offset).enumerate() {
        let Some(intent) = intents.get(intent_index) else {
            route_event_without_intent(event.clone(), instruments, &mut routed);
            continue;
        };
        let channel = event_channel(event);
        let route = instrument_route(instruments, channel);
        let press = match *event {
            MusicalEvent::NoteOn {
                channel,
                note,
                velocity,
                ..
            } => tile_press(
                instruments,
                intent,
                (channel, note, velocity),
                transpose_offset,
                sense,
            ),
            _ => None,
        };
        // The lane values ride with the press they come before; the Arp sends them with each of
        // its turns instead.
        let arp_takes = sense.is_some_and(|sense| sense.arp.mode != ArpMode::None);
        if let Some(sense) = sense.filter(|_| press.is_some() && !arp_takes) {
            let input = LaneInput::of_intent(intent);
            push_lane_controls(&mut routed, instruments, input, channel, sense);
        }
        match *event {
            MusicalEvent::NoteOn { .. } => {
                if let Some(press) = press {
                    routed.keys.push(KeyEvent::Press(press));
                    key_origin::tag_last(&mut routed.keys, sense, intent);
                }
            }
            MusicalEvent::NoteOff { channel, note } => {
                let pad = Pad::of_tile(intent.x, intent.y);
                if let Some(voice) = released_pad_voice(instruments, pad, channel) {
                    routed.keys.push(KeyEvent::release(channel, note, voice));
                    key_origin::tag_last(&mut routed.keys, sense, intent);
                }
            }
            MusicalEvent::Cc { .. } => {
                let mut event = event.clone();
                set_event_channel(&mut event, midi_event_channel(instruments, channel));
                push_control(&mut routed, route, event, false);
            }
        }
    }
    routed
}

/// The press of `channel`'s key `note` on `pad`, which a pitched instrument has no use for,
/// sounding as the instrument plays it now, naming no origin yet; None when it plays nothing.
fn press_on_pad(
    instruments: &[super::super::NativeInstrumentSlot],
    pad: Pad,
    channel: u8,
    note: u8,
    velocity: u8,
    transpose_offset: i8,
) -> Option<KeyPress> {
    let instrument = instruments.get(usize::from(channel))?;
    let (mut sound, length_ms) = match instrument.kind {
        InstrumentType::MidiDrum => match instrument.midi_drum_note_on(pad)? {
            MusicalEvent::NoteOn {
                channel,
                note,
                velocity: pad_velocity,
                duration_ms,
            } => (
                Sound::Midi {
                    channel,
                    note,
                    velocity: velocity_against_base(pad_velocity, velocity),
                },
                duration_ms,
            ),
            _ => return None,
        },
        InstrumentType::Drum => (
            Sound::Drum(drum_pad_hit(
                instrument,
                channel,
                pad,
                velocity,
                transpose_offset,
                Some(note),
            )?),
            None,
        ),
        InstrumentType::Sampler => (
            Sound::Sample(sampler_pad_hit(
                instrument,
                channel,
                pad,
                velocity,
                transpose_offset,
                Some(note),
            )?),
            None,
        ),
        _ => (
            pitched_sound(instruments, channel, note, velocity, transpose_offset)?,
            None,
        ),
    };
    sound.shape_velocity(instrument.velocity_shape);
    Some(KeyPress {
        slot: channel,
        pitch: note,
        sound,
        length_ms,
        holds: false,
        cuts: note_off_cuts(instrument),
        lane_source: None,
        origin: None,
        keyboard: None,
        arp_gap: None,
        #[cfg(test)]
        layer: None,
        #[cfg(test)]
        live: false,
    })
}

/// The voice a note-off on `pad` releases on a Drum or Sampler slot: the one assigned to it, or
/// none at all on an unassigned pad; Some(None) on other slots.
fn released_pad_voice(
    instruments: &[super::super::NativeInstrumentSlot],
    pad: Pad,
    channel: u8,
) -> Option<Option<u8>> {
    match instruments.get(usize::from(channel)) {
        Some(slot) if matches!(slot.kind, InstrumentType::Drum | InstrumentType::Sampler) => {
            pad_assignment(slot, pad).map(|assignment| Some(assignment.voice as u8))
        }
        _ => Some(None),
    }
}

/// Whether a note-off ends what `instrument` sounds: always in Hold, and on a One-Shot instrument
/// (every Drum and MIDI Drum is one) only with its Note Off at `cut`.
pub(in crate::native_runner) fn note_off_cuts(
    instrument: &super::super::NativeInstrumentSlot,
) -> bool {
    holds_keys(instrument) || instrument.note_off_cuts
}

/// Whether `instrument` holds a pressed key down until its release: in Hold, which no Drum or
/// MIDI Drum is.
pub(in crate::native_runner) fn holds_keys(
    instrument: &super::super::NativeInstrumentSlot,
) -> bool {
    !instrument.kind.strikes() && instrument.note_behavior == NoteBehavior::Hold
}

/// What a pitched instrument sounds for `note` on `channel` under `transpose_offset`: an internal
/// voice, or a note on its MIDI channel at its MIDI Velocity as `velocity` plays it; None when it plays no pitched note (a
/// disabled MIDI Inst.).
fn pitched_sound(
    instruments: &[super::super::NativeInstrumentSlot],
    channel: u8,
    mut note: u8,
    velocity: u8,
    transpose_offset: i8,
) -> Option<Sound> {
    let instrument = instruments.get(usize::from(channel))?;
    match (instrument.kind, instrument_route(instruments, channel)) {
        (kind, _) if kind.is_pitched_voice() => {
            transpose_note(&mut note, transpose_offset);
            Some(Sound::Audio {
                channel,
                note,
                velocity,
            })
        }
        (InstrumentType::Midi, InstrumentRoute::ExternalMidi) => {
            transpose_note(&mut note, transpose_offset);
            Some(Sound::Midi {
                channel: midi_event_channel(instruments, channel),
                note,
                velocity: velocity_against_base(instrument.midi_velocity, velocity),
            })
        }
        (InstrumentType::None, _) => Some(Sound::Audio {
            channel,
            note,
            velocity,
        }),
        _ => None,
    }
}

fn transpose_note(note: &mut u8, offset: i8) {
    *note = ((*note as i16) + offset as i16).clamp(0, 127) as u8;
}
