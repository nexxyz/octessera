use super::{
    PadEvent, RuntimeAdapterError, RuntimeErrorCode, RuntimeErrorDomain, RuntimeErrorFacts,
    RuntimeOperation, TileHit,
};
use platform_core::MusicalEvent;
use realtime_engine::synth::{EngineEvent, INSTRUMENT_SLOT_COUNT, TILE_PITCH_CENTS_LIMIT};
use std::time::Instant;

pub(crate) const MIN_NOTE_DURATION_MS: u32 = 10;
pub(crate) const MAX_NOTE_DURATION_MS: u32 = 86_400_000;

/// A musical event inside the engine's ranges; a note-on always carries its duration, and one at
/// velocity 0 is its note's note-off, as in MIDI. A controller passes as it is: the engine ignores
/// the numbers it does not know.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClampedMusicalEvent {
    NoteOn {
        channel: u8,
        note: u8,
        velocity: u8,
        duration_ms: u32,
    },
    NoteOff {
        channel: u8,
        note: u8,
    },
    Cc {
        channel: u8,
        controller: u8,
        value: u8,
    },
}

pub fn clamp_musical_event(event: &MusicalEvent) -> ClampedMusicalEvent {
    let channel = |channel: u8| channel.min((INSTRUMENT_SLOT_COUNT - 1) as u8);
    match *event {
        MusicalEvent::NoteOff {
            channel: slot,
            note,
        }
        | MusicalEvent::NoteOn {
            channel: slot,
            note,
            velocity: 0,
            ..
        } => ClampedMusicalEvent::NoteOff {
            channel: channel(slot),
            note: note.min(127),
        },
        MusicalEvent::NoteOn {
            channel: slot,
            note,
            velocity,
            duration_ms,
        } => ClampedMusicalEvent::NoteOn {
            channel: channel(slot),
            note: note.min(127),
            velocity: velocity.min(127),
            duration_ms: duration_ms
                .unwrap_or(MAX_NOTE_DURATION_MS)
                .clamp(MIN_NOTE_DURATION_MS, MAX_NOTE_DURATION_MS),
        },
        MusicalEvent::Cc {
            channel: slot,
            controller,
            value,
        } => ClampedMusicalEvent::Cc {
            channel: channel(slot),
            controller,
            value: value.min(127),
        },
    }
}

impl PadEvent {
    /// The event as the internal engine takes it, sounding at `at`; an error when it is out of
    /// the engine's ranges.
    pub fn engine_event(&self, at: Option<Instant>) -> Result<EngineEvent, RuntimeAdapterError> {
        let (event, in_range) = match *self {
            Self::Hit(TileHit {
                instrument_slot,
                voice,
                tile,
                pitch_cents,
                velocity,
                midi_note: _,
            }) => (
                EngineEvent::TileHit {
                    instrument_slot,
                    voice,
                    tile,
                    pitch_cents,
                    velocity,
                    at,
                },
                is_pad(instrument_slot, voice)
                    && (-TILE_PITCH_CENTS_LIMIT..=TILE_PITCH_CENTS_LIMIT).contains(&pitch_cents)
                    && (1..=127).contains(&velocity),
            ),
            Self::Release {
                instrument_slot,
                voice,
                tile,
            } => (
                EngineEvent::PadRelease {
                    instrument_slot,
                    voice,
                    tile,
                    at,
                },
                is_pad(instrument_slot, voice),
            ),
        };
        if !in_range {
            return Err(RuntimeAdapterError::from_facts(RuntimeErrorFacts::new(
                RuntimeErrorDomain::Audio,
                RuntimeErrorCode::InvalidPayload,
                RuntimeOperation::MusicalEvent,
                Some("invalid tile event slot, voice, pitch, or velocity".into()),
            )));
        }
        Ok(event)
    }
}

fn is_pad(instrument_slot: u8, voice: u8) -> bool {
    usize::from(instrument_slot) < INSTRUMENT_SLOT_COUNT && voice < 8
}
