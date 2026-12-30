//! What the held keys hear: the presses, releases and controls a step, live input or a Delay
//! sends them, in order, and what a pressed key sounds as.

use super::super::modulation::RoutedMusicalEvents;
use super::super::pad::Pad;
use super::super::player::{ArpTurn, Drain, Player};
use super::super::slot_control::SlotControl;
use crate::protocol::{PadEvent, PadHit};
use platform_core::MusicalEvent;

/// What a pressed key sounds as on its instrument.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(in crate::native_runner) enum Sound {
    Audio { channel: u8, note: u8, velocity: u8 },
    Midi { channel: u8, note: u8, velocity: u8 },
    Drum(PadHit),
    Sample(PadHit),
}

/// The voice a sound plays: two keys with one voice share it.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Voice {
    Audio(u8, u8),
    Midi(u8, u8),
    Pad(u8, u8, u8),
}

impl Sound {
    /// Its instrument's Vel Curve and then Vel Scale, the last step of a sound's velocity.
    pub(in crate::native_runner) fn shape_velocity(&mut self, shape: platform_core::VelocityShape) {
        let velocity = match self {
            Self::Audio { velocity, .. } | Self::Midi { velocity, .. } => velocity,
            Self::Drum(hit) | Self::Sample(hit) => &mut hit.velocity,
        };
        *velocity = shape.apply(*velocity);
    }

    pub(super) fn voice(&self) -> Voice {
        match self {
            Self::Audio { channel, note, .. } => Voice::Audio(*channel, *note),
            Self::Midi { channel, note, .. } => Voice::Midi(*channel, *note),
            Self::Drum(hit) | Self::Sample(hit) => {
                Voice::Pad(hit.instrument_slot, hit.voice, hit.pad)
            }
        }
    }

    pub(in crate::native_runner) fn velocity(&self) -> u8 {
        match self {
            Self::Audio { velocity, .. } | Self::Midi { velocity, .. } => *velocity,
            Self::Drum(hit) | Self::Sample(hit) => hit.velocity,
        }
    }

    /// The Sampler sample slot or Drum kit voice a pad plays; on Drum and Sampler slots a key is
    /// its pitch on that voice, so voices never cut each other.
    pub(in crate::native_runner) fn pad_voice(&self) -> Option<u8> {
        match self {
            Self::Drum(hit) | Self::Sample(hit) => Some(hit.voice),
            Self::Audio { .. } | Self::Midi { .. } => None,
        }
    }

    pub(in crate::native_runner) fn same_voice(&self, other: &Self) -> bool {
        self.voice() == other.voice()
    }

    /// Starts the sound, ending by itself after `length_ms`, if any.
    pub(in crate::native_runner) fn start_into(
        &self,
        length_ms: Option<u32>,
        out: &mut RoutedMusicalEvents,
    ) {
        let note_on = |channel: u8, note: u8, velocity: u8| MusicalEvent::NoteOn {
            channel,
            note,
            velocity,
            duration_ms: length_ms,
        };
        match self {
            Self::Audio {
                channel,
                note,
                velocity,
            } => out.audio.push(note_on(*channel, *note, *velocity)),
            Self::Midi {
                channel,
                note,
                velocity,
            } => out.midi.push(note_on(*channel, *note, *velocity)),
            Self::Drum(hit) | Self::Sample(hit) => out.pads.push(PadEvent::Hit(PadHit {
                length_ms,
                ..hit.clone()
            })),
        }
    }

    pub(super) fn end_into(&self, out: &mut RoutedMusicalEvents) {
        match self {
            Self::Audio { channel, note, .. } => out.audio.push(MusicalEvent::NoteOff {
                channel: *channel,
                note: *note,
            }),
            Self::Midi { channel, note, .. } => out.midi.push(MusicalEvent::NoteOff {
                channel: *channel,
                note: *note,
            }),
            Self::Drum(hit) | Self::Sample(hit) => out.pads.push(PadEvent::Release {
                instrument_slot: hit.instrument_slot,
                voice: hit.voice,
                pad: hit.pad,
            }),
        }
    }
}

/// A press of `slot`'s key `note`, as Link hands it over.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::native_runner) struct KeyPress {
    pub(in crate::native_runner) slot: u8,
    /// The note as played, before `transpose`.
    pub(in crate::native_runner) note: u8,
    /// None for a key that names no pad.
    pub(in crate::native_runner) pad: Option<Pad>,
    pub(in crate::native_runner) velocity: u8,
    /// Play Transpose, in semitones.
    pub(in crate::native_runner) transpose: i8,
    /// How far off `note` an Arp turn plays it, in semitones.
    pub(in crate::native_runner) shift: i8,
    /// An Arp turn's Gate; None for a press as long as its slot plays it.
    pub(in crate::native_runner) length_ms: Option<u32>,
    /// Down until a release whatever its slot's Note Mode, as a Notes In key on a MIDI Drum.
    pub(in crate::native_runner) holds: bool,
    /// A MIDI keyboard's key, which plays as `keyboard_sound` has it.
    pub(in crate::native_runner) keyboard: bool,
    pub(in crate::native_runner) player: Player,
    /// Whose turn it is, for an Arp's note.
    pub(in crate::native_runner) turn: Option<ArpTurn>,
}

impl KeyPress {
    /// Pressed by a finger or a Notes In key itself, not by an Arp turn of it.
    pub(in crate::native_runner) fn is_live(&self) -> bool {
        self.length_ms.is_none() && (self.keyboard || self.player.is_live())
    }
}

/// A release of `slot`'s key `note` on `pad`, or with none on every pad.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::native_runner) struct KeyRelease {
    pub(in crate::native_runner) slot: u8,
    pub(in crate::native_runner) note: u8,
    pub(in crate::native_runner) pad: Option<Pad>,
    /// From a finger or a Notes In key, which pressed the same pad; a step's Off may come from
    /// another pad than the one that struck.
    pub(in crate::native_runner) live: bool,
}

/// How a press plays on its slot as it lands.
#[derive(Clone, Copy, Debug)]
pub(in crate::native_runner) struct Landed {
    /// How long the note sounds on its own: a One-Shot instrument's Gate, an Arp turn's Gate or
    /// a MIDI Drum's Duration; None while it sounds until a release or plays its sample out.
    pub(in crate::native_runner) length_ms: Option<u32>,
    /// Down until a release.
    pub(in crate::native_runner) holds: bool,
    /// False for a One-Shot instrument set to ignore note-offs: its release ends the key but
    /// leaves the sound to play out.
    pub(in crate::native_runner) cuts: bool,
    /// An Arp turn that ends by its own length, not by its key's release.
    pub(in crate::native_runner) gated: bool,
}

impl KeyEvent {
    pub(in crate::native_runner) fn is_control(&self) -> bool {
        matches!(self, Self::Control(..))
    }
}

/// What sources send the instrument keyboards, in the order they play.
#[derive(Clone, Debug, PartialEq)]
pub(in crate::native_runner) enum KeyEvent {
    /// A press, with what it sounds as once `land_keys` worked that out.
    Press(KeyPress, Option<Sound>),
    /// A release, with the voice its pad plays once `land_keys` looked it up, or none for every
    /// voice of the key.
    Release(KeyRelease, Option<u8>),
    /// A release of the key an Arp struck turns of: it ends what still sounds of them, on every pad
    /// they struck, while a turn with a Gate plays the length it was struck with.
    ReleaseTurns { slot: u8, note: u8, turn: ArpTurn },
    /// Releases every key the slots in this bit mask hold, but for those `drain` leaves down and,
    /// unless it leaves nothing, those a release in `kept` would let up.
    ReleaseAll {
        slots: u16,
        drain: Drain,
        kept: Box<[KeyRelease]>,
    },
    /// What a tile's lanes move on its slot, which rides with the press right after it.
    Control(SlotControl),
    /// Where one tick ends and the next begins at one time, as a round or phase of a pulse step
    /// changes: releases go before presses only within a tick.
    NextTick,
}
