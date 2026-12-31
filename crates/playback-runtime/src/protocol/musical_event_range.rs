use super::{
    PadEvent, PadHit, RuntimeAdapterError, RuntimeErrorCode, RuntimeErrorDomain, RuntimeErrorFacts,
    RuntimeOperation,
};
use platform_core::MusicalEvent;
use realtime_engine::synth::{EngineEvent, INSTRUMENT_SLOT_COUNT, PAD_PITCH_CENTS_LIMIT};
use std::time::Instant;

pub(crate) const MIN_NOTE_DURATION_MS: u32 = 10;
pub(crate) const MAX_NOTE_DURATION_MS: u32 = 86_400_000;

/// The event as the internal engine takes it, sounding at `at`, inside the engine's ranges; a note-on
/// always carries its duration. A controller passes as it is: the engine ignores the numbers it
/// does not know.
pub fn musical_engine_event(event: &MusicalEvent, at: Option<Instant>) -> EngineEvent {
    let slot = |channel: u8| channel.min((INSTRUMENT_SLOT_COUNT - 1) as u8);
    match *event {
        MusicalEvent::NoteOff { channel, note } => EngineEvent::NoteOff {
            instrument_slot: slot(channel),
            note: note.min(127),
            at,
        },
        MusicalEvent::NoteOn {
            channel,
            note,
            velocity,
            duration_ms,
        } => EngineEvent::NoteOn {
            instrument_slot: slot(channel),
            note: note.min(127),
            velocity: velocity.min(127),
            duration_ms: duration_ms
                .unwrap_or(MAX_NOTE_DURATION_MS)
                .clamp(MIN_NOTE_DURATION_MS, MAX_NOTE_DURATION_MS),
            at,
        },
        MusicalEvent::Cc {
            channel,
            controller,
            value,
        } => EngineEvent::Cc {
            instrument_slot: slot(channel),
            controller,
            value: value.min(127),
            at,
        },
    }
}

impl PadEvent {
    /// The event as the internal engine takes it, sounding at `at`; an error when it is out of
    /// the engine's ranges.
    pub fn engine_event(&self, at: Option<Instant>) -> Result<EngineEvent, RuntimeAdapterError> {
        let (event, in_range) = match *self {
            Self::Hit(PadHit {
                instrument_slot,
                voice,
                pad,
                pitch_cents,
                velocity,
                length_ms,
                midi_note: _,
            }) => (
                EngineEvent::PadHit {
                    instrument_slot,
                    voice,
                    pad,
                    pitch_cents,
                    velocity,
                    duration_ms: length_ms
                        .map(|ms| ms.clamp(MIN_NOTE_DURATION_MS, MAX_NOTE_DURATION_MS)),
                    at,
                },
                is_pad(instrument_slot, voice)
                    && (-PAD_PITCH_CENTS_LIMIT..=PAD_PITCH_CENTS_LIMIT).contains(&pitch_cents)
                    && (1..=127).contains(&velocity),
            ),
            Self::Release {
                instrument_slot,
                voice,
                pad,
            } => (
                EngineEvent::PadRelease {
                    instrument_slot,
                    voice,
                    pad,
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
                Some("invalid pad event slot, voice, pitch, or velocity".into()),
            )));
        }
        Ok(event)
    }
}

fn is_pad(instrument_slot: u8, voice: u8) -> bool {
    usize::from(instrument_slot) < INSTRUMENT_SLOT_COUNT && voice < 8
}
