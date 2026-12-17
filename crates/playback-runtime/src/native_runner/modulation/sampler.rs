use super::super::NativeLinkLayer;
use crate::native_runner::held_keys::{KeyEvent, KeyPress, Sound};
use crate::native_runner::{ArpMode, InstrumentType};
use platform_core::{MusicalEvent, NoteBehavior, TileTriggerIntent};

mod event_route;
mod intent_values;
mod key_origin;
mod lane_press;
mod routed_events;
mod tile_hits;

pub(in crate::native_runner) use event_route::event_channel;
use event_route::{instrument_route, push_control, route_event_without_intent, set_event_channel};
pub(super) use event_route::{midi_event_channel, InstrumentRoute};
#[cfg(test)]
pub(in crate::native_runner) use intent_values::bend_lane_position;
#[cfg(test)]
pub(in crate::native_runner) use intent_values::value_from_lane;
pub(in crate::native_runner) use intent_values::{
    bend_share_from_intent, cc_events_from_intent, velocity_from_intent,
};
pub(in crate::native_runner) use lane_press::{
    lane_controls, press_at_lanes, shape_press_velocity, shape_routed_velocities, LaneSource,
};
use lane_press::{push_lane_controls, tile_press};
pub(in crate::native_runner) use routed_events::RoutedMusicalEvents;
use tile_hits::velocity_against_base;
pub(in crate::native_runner) use tile_hits::{
    drum_hit_for_intent, sampler_hit_for_intent, tile_release,
};

#[cfg(test)]
pub(in crate::native_runner) fn apply_sampler_assignments_for_instruments(
    events: Vec<MusicalEvent>,
    intents: &[TileTriggerIntent],
    mapped_event_offset: usize,
    instruments: &[super::super::NativeInstrumentSlot],
    sense: Option<&NativeLinkLayer>,
) -> Vec<MusicalEvent> {
    let routed = apply_sampler_assignments_for_instruments_routed(
        events,
        intents,
        mapped_event_offset,
        instruments,
        sense,
        0,
    )
    .sounded(instruments);
    routed.audio.into_iter().chain(routed.midi).collect()
}

/// Routes a step's events: each note-on becomes a press of the key the event names, sounding as
/// its instrument plays it now (Play Transpose, MIDI channel, Drum or Sampler tile); each note-off
/// a release of that key. A press takes its Note Mode and Gate when it lands.
pub(in crate::native_runner) fn apply_sampler_assignments_for_instruments_routed(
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
            push_lane_controls(&mut routed, instruments, intent, channel, sense);
        }
        match *event {
            MusicalEvent::NoteOn { .. } => {
                if let Some(press) = press {
                    routed.keys.push(KeyEvent::Press(press));
                    key_origin::tag_last(&mut routed.keys, sense, intent);
                }
            }
            MusicalEvent::NoteOff { channel, note } => {
                if let Some(pad) = release_pad(instruments, intent, channel, note) {
                    routed.keys.push(KeyEvent::release(channel, note, pad));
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

/// The press of `channel`'s key `note` from `intent`'s tile, sounding as the instrument plays it
/// now, naming no origin yet; None when the instrument plays nothing for it.
fn press_for_intent(
    instruments: &[super::super::NativeInstrumentSlot],
    intent: &TileTriggerIntent,
    channel: u8,
    note: u8,
    velocity: u8,
    transpose_offset: i8,
) -> Option<KeyPress> {
    let instrument = instruments.get(usize::from(channel))?;
    let (sound, length_ms) = match instrument.kind {
        InstrumentType::MidiDrum => match instrument.midi_drum_note_on(intent)? {
            MusicalEvent::NoteOn {
                channel,
                note,
                velocity: tile_velocity,
                duration_ms,
            } => (
                Sound::Midi {
                    channel,
                    note,
                    velocity: velocity_against_base(tile_velocity, velocity),
                },
                duration_ms,
            ),
            _ => return None,
        },
        InstrumentType::Drum => (
            Sound::Drum(drum_hit_for_intent(
                instruments,
                channel,
                intent,
                velocity,
                transpose_offset,
                Some(note),
            )?),
            None,
        ),
        InstrumentType::Sampler => (
            Sound::Sample(sampler_hit_for_intent(
                instrument,
                channel,
                intent,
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

/// The sample pad a note-off from `intent`'s tile releases on a Drum or Sampler slot: the one
/// stamped on that tile, or none at all on an unstamped tile; Some(None) on other slots.
pub(in crate::native_runner) fn release_pad(
    instruments: &[super::super::NativeInstrumentSlot],
    intent: &TileTriggerIntent,
    channel: u8,
    note: u8,
) -> Option<Option<u8>> {
    let Some(instrument) = instruments.get(usize::from(channel)) else {
        return Some(None);
    };
    match instrument.kind {
        InstrumentType::Drum => drum_hit_for_intent(instruments, channel, intent, 0, 0, Some(note))
            .map(|hit| Some(hit.voice)),
        InstrumentType::Sampler => {
            sampler_hit_for_intent(instrument, channel, intent, 0, 0, Some(note))
                .map(|hit| Some(hit.voice))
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
    let strikes = matches!(
        instrument.kind,
        InstrumentType::Drum | InstrumentType::MidiDrum
    );
    !strikes && instrument.note_behavior == NoteBehavior::Hold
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
        (InstrumentType::Synth | InstrumentType::Fm | InstrumentType::Pluck, _) => {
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

pub(in crate::native_runner) fn sampler_assignment_velocity(
    source_velocity: u8,
    assignment: &super::super::NativeSampleAssignment,
    instrument: &super::super::NativeInstrumentSlot,
) -> u8 {
    let level = assignment
        .level
        .as_deref()
        .filter(|_| instrument.sample_velocity_levels_enabled);
    let base: u8 = match level {
        Some("high") => instrument.sample_velocity_high,
        Some("medium") => instrument.sample_velocity_medium,
        Some("low") => instrument.sample_velocity_low,
        _ => instrument.sample_base_velocity,
    };
    tile_hits::scale_velocity(base, source_velocity)
}
