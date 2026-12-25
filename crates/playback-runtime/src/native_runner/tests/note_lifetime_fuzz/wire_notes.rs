//! The notes the runner played for the stall run's wire, read from its messages: which it sent
//! itself or Send MIDI copied, with each one's Gate, and which keys and channels it cut short.

use super::super::*;
use crate::runtime::RuntimeConfig;
use std::collections::BTreeSet;

/// Whether the runtime copies `slot`'s internal notes to MIDI out: Send MIDI all inst.
pub(super) fn copies(config: &RuntimeConfig, slot: u8) -> bool {
    config.midi_out_enabled
        && config
            .midi_out_internal_channels
            .checked_shr(u32::from(slot))
            .is_some_and(|channels| channels & 1 != 0)
}

/// Each note-on the runner played for the wire, in order, as its (channel, note) and length:
/// its MIDI notes and the Send MIDI copies of its internal notes and tile hits, each copied as
/// Send MIDI stood when the runtime took it, from `config` on through each config change.
pub(super) fn gates(
    messages: &[RunnerMessage],
    config: &RuntimeConfig,
) -> Vec<((u8, u8), Option<u32>)> {
    let mut config = config;
    let mut gates = Vec::new();
    for message in messages {
        match message {
            RunnerMessage::RuntimeConfigChanged { config: next } => config = next,
            RunnerMessage::MidiEvents { events } | RunnerMessage::MusicalEvents { events } => {
                let midi = matches!(message, RunnerMessage::MidiEvents { .. });
                for event in events {
                    if let MusicalEvent::NoteOn {
                        channel,
                        note,
                        duration_ms,
                        ..
                    } = *event
                    {
                        if midi || copies(config, channel) {
                            gates.push(((channel & 15, note), duration_ms));
                        }
                    }
                }
            }
            RunnerMessage::PadEvents { events } => {
                for hit in events.iter().filter_map(PadEvent::hit) {
                    if copies(config, hit.instrument_slot) {
                        let key = (hit.instrument_slot & 15, hit.midi_note);
                        gates.push((key, Some(100)));
                    }
                }
            }
            _ => {}
        }
    }
    gates
}

/// The keys, as (channel, note), the runner struck or ended for the wire in `messages`, and
/// the channels it sent All Notes Off on: a note of theirs may end before its Gate. A note-on
/// is copied as Send MIDI stood when the runtime took it, and joins `copied`; the next internal
/// note-off of a key in `copied` ends the copy still sounding there, even after Send MIDI stopped
/// copying its channel, and takes the key out of it.
pub(super) fn cuts(
    messages: &[RunnerMessage],
    config: &RuntimeConfig,
    copied: &mut BTreeSet<(u8, u8)>,
) -> (BTreeSet<(u8, u8)>, u16) {
    let mut config = config;
    let (mut keys, mut channels) = (BTreeSet::new(), 0_u16);
    for message in messages {
        match message {
            RunnerMessage::RuntimeConfigChanged { config: next } => config = next,
            RunnerMessage::MidiEvents { events } | RunnerMessage::MusicalEvents { events } => {
                let midi = matches!(message, RunnerMessage::MidiEvents { .. });
                for event in events {
                    match *event {
                        MusicalEvent::NoteOn { channel, note, .. }
                            if midi || copies(config, channel) =>
                        {
                            if !midi {
                                copied.insert((channel & 15, note));
                            }
                            keys.insert((channel & 15, note));
                        }
                        MusicalEvent::NoteOff { channel, note } => {
                            let key = (channel & 15, note);
                            let ended_copy = !midi && copied.remove(&key);
                            if midi || copies(config, channel) || ended_copy {
                                keys.insert(key);
                            }
                        }
                        MusicalEvent::Cc {
                            channel,
                            controller: 120 | 123,
                            ..
                        } if midi => channels |= 1 << (channel & 15),
                        _ => {}
                    }
                }
            }
            RunnerMessage::PadEvents { events } => {
                for hit in events.iter().filter_map(PadEvent::hit) {
                    if copies(config, hit.instrument_slot) {
                        keys.insert((hit.instrument_slot & 15, hit.midi_note));
                    }
                }
            }
            _ => {}
        }
    }
    (keys, channels)
}
