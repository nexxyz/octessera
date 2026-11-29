use platform_core::MusicalEvent;
use std::collections::BTreeMap;
use std::time::{Duration, Instant};

/// Notes started on each output lane, keyed by `(audio, channel, note)`, with the runtime time
/// they stop sounding on their own, held notes never, and when the latest of them sounds.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct SoundingNotes {
    until: BTreeMap<(bool, u8, u8), (Duration, Instant)>,
}

impl SoundingNotes {
    /// Records note-ons and returns false for a note-off whose note is not sounding. A note-on
    /// or note-off without a stamp `at` sounds at `host_now`; a note-off that would sound before
    /// the latest note-on of its note, one sent ahead of its pulse, is stamped with it instead.
    pub(super) fn admit(
        &mut self,
        audio: bool,
        event: &MusicalEvent,
        now: Duration,
        at: &mut Option<Instant>,
        host_now: Instant,
    ) -> bool {
        let sounds_at = at.unwrap_or(host_now);
        match *event {
            MusicalEvent::NoteOn {
                channel,
                note,
                duration_ms,
                ..
            } => {
                let until = duration_ms.map_or(Duration::MAX, |duration_ms| {
                    now.saturating_add(Duration::from_millis(u64::from(duration_ms)))
                });
                let sounding = self
                    .until
                    .entry((audio, channel, note))
                    .or_insert((until, sounds_at));
                *sounding = (sounding.0.max(until), sounding.1.max(sounds_at));
                true
            }
            MusicalEvent::NoteOff { channel, note } => {
                let Some((until, struck)) = self.until.remove(&(audio, channel, note)) else {
                    return false;
                };
                if struck > sounds_at {
                    *at = Some(struck);
                }
                until > now
            }
            MusicalEvent::Cc { .. } => true,
        }
    }

    pub(super) fn clear(&mut self) {
        self.until.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MS: Duration = Duration::from_millis(1);

    fn admit(notes: &mut SoundingNotes, audio: bool, event: &MusicalEvent, now: Duration) -> bool {
        notes.admit(audio, event, now, &mut None, Instant::now())
    }

    fn note_on(duration_ms: Option<u32>) -> MusicalEvent {
        MusicalEvent::NoteOn {
            channel: 1,
            note: 60,
            velocity: 100,
            duration_ms,
        }
    }

    const NOTE_OFF: MusicalEvent = MusicalEvent::NoteOff {
        channel: 1,
        note: 60,
    };

    #[test]
    fn note_off_passes_only_while_its_note_sounds() {
        let mut notes = SoundingNotes::default();
        assert!(!admit(&mut notes, true, &NOTE_OFF, Duration::ZERO));
        assert!(admit(&mut notes, true, &note_on(Some(100)), Duration::ZERO));
        assert!(!admit(&mut notes, false, &NOTE_OFF, MS * 50));
        assert!(admit(&mut notes, true, &NOTE_OFF, MS * 50));
        assert!(!admit(&mut notes, true, &NOTE_OFF, MS * 60));
        assert!(admit(&mut notes, true, &note_on(Some(100)), MS * 100));
        assert!(!admit(&mut notes, true, &NOTE_OFF, MS * 200));
    }

    #[test]
    fn retrigger_keeps_the_longest_sounding_note() {
        let mut notes = SoundingNotes::default();
        admit(&mut notes, true, &note_on(Some(100)), Duration::ZERO);
        admit(&mut notes, true, &note_on(Some(100)), MS * 80);
        assert!(admit(&mut notes, true, &NOTE_OFF, MS * 150));
        admit(&mut notes, true, &note_on(None), MS * 200);
        admit(&mut notes, true, &note_on(Some(10)), MS * 210);
        assert!(admit(&mut notes, true, &NOTE_OFF, MS * 10_000));
    }

    #[test]
    fn clear_forgets_silenced_notes() {
        let mut notes = SoundingNotes::default();
        admit(&mut notes, true, &note_on(None), Duration::ZERO);
        notes.clear();
        assert!(!admit(&mut notes, true, &NOTE_OFF, MS * 1));
    }

    /// A note-on sent ahead of its pulse, then a tempo rise or a key-up between pulses: the
    /// note-off, stamped earlier or not at all, takes the note-on's stamp.
    #[test]
    fn a_note_off_never_sounds_before_its_notes_latest_note_on() {
        let host_now = Instant::now();
        let struck = host_now + MS * 15;
        for off_at in [None, Some(host_now + MS * 10)] {
            let mut notes = SoundingNotes::default();
            notes.admit(
                true,
                &note_on(None),
                Duration::ZERO,
                &mut Some(struck),
                host_now,
            );
            let mut at = off_at;
            assert!(notes.admit(true, &NOTE_OFF, Duration::ZERO, &mut at, host_now));
            assert_eq!(at, Some(struck), "{off_at:?}");
        }
        let mut notes = SoundingNotes::default();
        notes.admit(true, &note_on(None), Duration::ZERO, &mut None, host_now);
        let mut at = None;
        assert!(notes.admit(true, &NOTE_OFF, Duration::ZERO, &mut at, host_now + MS));
        assert_eq!(
            at, None,
            "a note-on already sounding leaves the note-off unstamped"
        );
    }
}
