use super::{ControlDrain, SynthEngine};
use crate::timed_events::{MusicalEvent, Placement, TimedEvents};
use crate::EngineEvent;

impl ControlDrain<'_> {
    /// Starts the parked events whose frame falls inside this refill's window.
    pub(super) fn apply_due_parked_events(
        &mut self,
        engine: &mut SynthEngine,
        source_event_sample_clock: Option<u64>,
        timed: &mut TimedEvents,
    ) -> u64 {
        let mut applied = 0;
        while let Some((frame, event)) = timed.park.pop_due(timed.window.end()) {
            let offset = match timed.window.place_frame(i128::from(frame)) {
                Placement::Now(offset) => offset,
                Placement::Late(frames_late) => {
                    timed.count_late(frames_late);
                    0
                }
                Placement::Park(_) => {
                    timed.count_late(0);
                    0
                }
            };
            let allow_note_on = !self.emergency_retirement_is_blocked();
            apply_musical(
                engine,
                event,
                source_event_sample_clock,
                offset,
                allow_note_on,
            );
            applied += 1;
        }
        applied
    }

    pub(super) fn apply_musical_event(
        &mut self,
        engine: &mut SynthEngine,
        event: EngineEvent,
        source_event_sample_clock: Option<u64>,
        timed: &mut TimedEvents,
    ) {
        let Some((event, at)) = MusicalEvent::split(event) else {
            return;
        };
        let offset = match timed.place(&event, at) {
            Placement::Now(offset) => offset,
            Placement::Park(frame) => {
                let parked = timed.park.insert(frame, event);
                debug_assert!(
                    parked,
                    "the drain takes musical events only while the park has room"
                );
                return;
            }
            Placement::Late(frames_late) => {
                timed.count_late(frames_late);
                0
            }
        };
        let allow_note_on = !self.emergency_retirement_is_blocked();
        apply_musical(
            engine,
            event,
            source_event_sample_clock,
            offset,
            allow_note_on,
        );
    }
}

fn apply_musical(
    engine: &mut SynthEngine,
    event: MusicalEvent,
    source_event_sample_clock: Option<u64>,
    offset: u32,
    allow_note_on: bool,
) {
    let apply = |engine: &mut SynthEngine| match event {
        MusicalEvent::NoteOn {
            instrument_slot,
            note,
            velocity,
            duration_ms,
        } if allow_note_on => engine.note_on(instrument_slot, note, velocity, duration_ms),
        MusicalEvent::NoteOn { .. } => {}
        MusicalEvent::PadHit {
            instrument_slot,
            voice,
            pad,
            pitch_cents,
            velocity,
            duration_ms,
        } if allow_note_on => {
            engine.pad_hit(
                instrument_slot,
                voice,
                pad,
                pitch_cents,
                velocity,
                duration_ms,
            );
        }
        MusicalEvent::PadHit { .. } => {}
        MusicalEvent::PadRelease {
            instrument_slot,
            voice,
            pad,
        } => engine.pad_release(instrument_slot, voice, pad),
        MusicalEvent::NoteOff {
            instrument_slot,
            note,
        } => engine.note_off(instrument_slot, note),
        MusicalEvent::Cc {
            instrument_slot,
            controller,
            value,
        } => engine.cc(instrument_slot, controller, value),
        MusicalEvent::TempoAnchor(anchor) => engine.tempo_anchor(anchor),
    };
    ControlDrain::apply_source_event(engine, source_event_sample_clock, |engine| {
        if offset == 0 {
            apply(engine)
        } else {
            engine.with_event_frame_offset(offset, apply)
        }
    });
}
