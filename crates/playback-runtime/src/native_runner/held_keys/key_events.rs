//! What the held keys hear: the presses, releases and controls a step, live input or a Delay
//! sends them, in order, and what a pressed key sounds as.

use super::super::live_keys::LiveFinger;
use super::super::modulation::RoutedMusicalEvents;
use super::super::slot_control::{ControlPlace, ControlValue, SlotControl};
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

    pub(in crate::native_runner) fn note_mut(&mut self) -> Option<&mut u8> {
        match self {
            Self::Audio { note, .. } | Self::Midi { note, .. } => Some(note),
            Self::Drum(_) | Self::Sample(_) => None,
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
            Self::Drum(hit) | Self::Sample(hit) => out.pads.push(PadEvent::Hit(hit.clone())),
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

/// A source's note-on for `slot`'s key `pitch`, with what it sounds as.
#[derive(Clone, Debug, PartialEq)]
pub(in crate::native_runner) struct KeyPress {
    pub(in crate::native_runner) slot: u8,
    pub(in crate::native_runner) pitch: u8,
    pub(in crate::native_runner) sound: Sound,
    /// An Arp turn's Gate; None for a press as long as its slot plays it.
    pub(in crate::native_runner) length_ms: Option<u32>,
    /// Down until a release whatever its slot's Note Mode, as a Notes In key on a MIDI Drum.
    pub(in crate::native_runner) holds: bool,
    /// The tile it was pressed from, for each Arp turn to play it at the X/Y lanes as they are
    /// then; None for a key from no tile.
    pub(in crate::native_runner) lane_source:
        Option<super::super::modulation::tile_routing::LaneSource>,
    /// The tile its On came from, or on a scan the lane, whose Off drops it while it waits for
    /// its Delay or Retrig; None for Notes In and events with no tile.
    pub(in crate::native_runner) origin: Option<u8>,
    /// The velocity of the Notes In key that pressed it, if one did: a closing Trigger Gate
    /// leaves it down, and each Arp turn strikes it again from this velocity.
    pub(in crate::native_runner) keyboard: Option<u8>,
    /// While its layer's Arp is on, its place among its event's Retrig hits: each earlier hit
    /// keeps the key in its Arp pool for the Arp Gate of the gap, the last until its Off. None
    /// for a press with no Retrig copies.
    pub(in crate::native_runner) arp_gap: Option<super::super::link_arp_pool::ArpGap>,
    /// The layer whose Link routed it; None for a Notes In key.
    pub(in crate::native_runner) layer: Option<u8>,
    /// Whether it was pressed live, by a finger or a step's live tile, so its layer pausing leaves
    /// it down.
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
}

/// Who pressed a key, which says what drains leave it down.
#[derive(Clone, Copy, Debug)]
pub(in crate::native_runner) struct KeySource {
    layer: Option<u8>,
    /// The smallest drain setting that leaves it down on any layer; None for a step's key.
    spared_from: Option<Spares>,
}

/// The keys a drain leaves down.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub(in crate::native_runner) enum Spares {
    #[default]
    Nothing,
    /// The live keys of layers without an Arp, as a pitch move that keeps an Arp's pools does.
    HeldLive,
    /// The Notes In keys, as a closing Trigger Gate does.
    Keyboard,
    /// Those, the fingers' keys and every other layer's own, as a pausing layer does.
    Live,
}

impl Spares {
    /// Whether draining `layer` leaves down a key `source` pressed.
    pub(in crate::native_runner) fn leaves(self, layer: u8, source: KeySource) -> bool {
        source.spared_from.is_some_and(|from| self >= from)
            || self == Self::Live && source.layer.is_some_and(|by| by != layer)
    }
}

impl KeyPress {
    pub(in crate::native_runner) fn source(&self) -> KeySource {
        KeySource {
            layer: self.layer,
            spared_from: match (self.keyboard, self.live) {
                (Some(_), _) => Some(Spares::Keyboard),
                (None, true) => Some(Spares::Live),
                (None, false) => None,
            },
        }
    }

    /// The finger or Notes In key that holds it down; None for a step's press.
    pub(in crate::native_runner) fn finger(&self) -> Option<LiveFinger> {
        match (self.keyboard, &self.lane_source) {
            (Some(_), _) => Some(LiveFinger::Note(self.pitch)),
            (None, Some(source)) => source.finger,
            (None, None) => None,
        }
    }
}

/// Names `layer` as the one that played each press in `routed`.
pub(in crate::native_runner) fn tag_layer(
    mut routed: RoutedMusicalEvents,
    layer: usize,
) -> RoutedMusicalEvents {
    for event in &mut routed.keys {
        if let KeyEvent::Press(press) = event {
            press.layer = Some(layer as u8);
        }
    }
    routed
}

impl KeyEvent {
    pub(in crate::native_runner) fn is_bend(&self) -> bool {
        matches!(
            self,
            Self::Control(
                SlotControl {
                    value: ControlValue::Bend(_),
                    ..
                },
                _
            )
        )
    }

    /// The release of `slot`'s key `pitch`, on `pad_voice` or with none on every voice.
    pub(in crate::native_runner) fn release(slot: u8, pitch: u8, pad_voice: Option<u8>) -> Self {
        Self::Release {
            slot,
            pitch,
            pad_voice,
            tile: None,
            finger: None,
        }
    }
}

/// What sources send the instrument keyboards, in the order they play.
#[derive(Clone, Debug, PartialEq)]
pub(in crate::native_runner) enum KeyEvent {
    Press(KeyPress),
    /// Releases `slot`'s key `pitch`, on one pad voice or, with none, on every voice.
    Release {
        slot: u8,
        pitch: u8,
        pad_voice: Option<u8>,
        /// The tile its Off came from, or on a scan the lane, as a press's origin.
        tile: Option<u8>,
        /// The finger or Notes In key that let go, for an Arp pool to let only its key go; None for
        /// a step's Off.
        finger: Option<LiveFinger>,
    },
    /// Drains `layer`: releases every key the slots in this bit mask hold, but for those `spares`
    /// leaves down.
    ReleaseAll {
        layer: u8,
        slots: u16,
        spares: Spares,
    },
    /// What a tile's lanes move on its slot, which rides with the press right after it, and where
    /// it plays. The runner sends a bend through the slot's bend, in order with the notes around
    /// it.
    Control(SlotControl, ControlPlace),
    /// Where one tick ends and the next begins at one time, as a round or phase of a pulse step
    /// changes: releases go before presses only within a tick.
    NextTick,
}
