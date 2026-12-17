//! Where an event goes: an internal slot's to the engine, a MIDI Inst.'s to its MIDI channel, an
//! Off MIDI Inst.'s nowhere; and how an event that names no tile becomes a key or a control.

use super::tile_hits::velocity_against_base;
use super::{note_off_cuts, RoutedMusicalEvents};
use crate::native_runner::held_keys::{KeyEvent, KeyPress, Sound};
use crate::native_runner::{InstrumentType, NativeInstrumentSlot};
use platform_core::MusicalEvent;

#[derive(Clone, Copy)]
pub(in crate::native_runner::modulation) enum InstrumentRoute {
    InternalAudio,
    ExternalMidi,
    Muted,
}

pub(in crate::native_runner::modulation) fn instrument_route(
    instruments: &[NativeInstrumentSlot],
    slot_channel: u8,
) -> InstrumentRoute {
    let Some(instrument) = instruments.get(slot_channel as usize) else {
        return InstrumentRoute::InternalAudio;
    };
    if !instrument.kind.is_midi() {
        return InstrumentRoute::InternalAudio;
    }
    if instrument.midi_output_channel().is_some() {
        InstrumentRoute::ExternalMidi
    } else {
        InstrumentRoute::Muted
    }
}

/// Routes an event that names no tile: a note-on sounds untransposed on its slot, on a MIDI Inst.
/// at its MIDI Velocity, and a Drum or MIDI Drum slot, which plays tiles, takes no such note-on.
pub(in crate::native_runner::modulation) fn route_event_without_intent(
    mut event: MusicalEvent,
    instruments: &[NativeInstrumentSlot],
    out: &mut RoutedMusicalEvents,
) {
    let channel = event_channel(&event);
    let instrument = instruments.get(usize::from(channel));
    match event {
        MusicalEvent::NoteOff { channel, note } => {
            out.keys.push(KeyEvent::release(channel, note, None));
            return;
        }
        MusicalEvent::NoteOn { note, velocity, .. } => {
            if instrument.is_some_and(|instrument| {
                matches!(
                    instrument.kind,
                    InstrumentType::Drum | InstrumentType::MidiDrum
                )
            }) {
                return;
            }
            let sound = match (instrument_route(instruments, channel), instrument) {
                (InstrumentRoute::InternalAudio, _) => Sound::Audio {
                    channel,
                    note,
                    velocity,
                },
                (InstrumentRoute::ExternalMidi, Some(instrument)) => Sound::Midi {
                    channel: midi_event_channel(instruments, channel),
                    note,
                    velocity: velocity_against_base(instrument.midi_velocity, velocity),
                },
                (InstrumentRoute::ExternalMidi | InstrumentRoute::Muted, _) => return,
            };
            out.keys.push(KeyEvent::Press(KeyPress {
                slot: channel,
                pitch: note,
                sound,
                length_ms: None,
                holds: false,
                cuts: instrument.is_none_or(note_off_cuts),
                lane_source: None,
                origin: None,
                keyboard: None,
                arp_gap: None,
                #[cfg(test)]
                layer: None,
                #[cfg(test)]
                live: false,
            }));
            return;
        }
        MusicalEvent::Cc { .. } => {}
    }
    let route = instrument_route(instruments, channel);
    if matches!(route, InstrumentRoute::ExternalMidi) {
        set_event_channel(&mut event, midi_event_channel(instruments, channel));
    }
    push_control(out, route, event, false);
}

/// Pushes `event` on `route`'s lane; `lane` marks a tile's X/Y lane value.
pub(in crate::native_runner::modulation) fn push_control(
    out: &mut RoutedMusicalEvents,
    route: InstrumentRoute,
    event: MusicalEvent,
    lane: bool,
) {
    let midi = match route {
        InstrumentRoute::InternalAudio => false,
        InstrumentRoute::ExternalMidi => true,
        InstrumentRoute::Muted => return,
    };
    out.keys.push(KeyEvent::Control { midi, lane, event });
}

pub(in crate::native_runner) fn event_channel(event: &MusicalEvent) -> u8 {
    match event {
        MusicalEvent::NoteOn { channel, .. }
        | MusicalEvent::NoteOff { channel, .. }
        | MusicalEvent::Cc { channel, .. } => *channel,
    }
}

pub(in crate::native_runner::modulation) fn set_event_channel(
    event: &mut MusicalEvent,
    next_channel: u8,
) {
    match event {
        MusicalEvent::NoteOn { channel, .. }
        | MusicalEvent::NoteOff { channel, .. }
        | MusicalEvent::Cc { channel, .. } => *channel = next_channel,
    }
}

pub(in crate::native_runner::modulation) fn midi_event_channel(
    instruments: &[NativeInstrumentSlot],
    slot_channel: u8,
) -> u8 {
    instruments
        .get(slot_channel as usize)
        .and_then(NativeInstrumentSlot::midi_output_channel)
        .unwrap_or(slot_channel)
}
