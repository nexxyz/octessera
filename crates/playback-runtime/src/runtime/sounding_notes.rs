use crate::protocol::{PadEvent, TileHit};
use platform_core::MusicalEvent;
use std::collections::BTreeMap;
use std::time::{Duration, Instant};

/// Notes started on each output lane, keyed by `(audio, channel, note)`, with the runtime time
/// they stop sounding on their own, held notes never; and per key, and per Drum or Sampler
/// tile event's `(slot, voice, tile)`, when its latest press and release sound.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct SoundingNotes {
    until: BTreeMap<(bool, u8, u8), Duration>,
    latest: BTreeMap<(bool, u8, u8), (Instant, Instant)>,
    latest_pad_events: BTreeMap<(u8, u8, u8), (Instant, Instant)>,
}

impl SoundingNotes {
    /// Records note-ons and returns false for a note-off whose note is not sounding. A note-on
    /// or note-off without a stamp `at` sounds at `host_now`. A note-off that would sound before
    /// the latest note-on of its key, one sent ahead of its pulse, is stamped with it instead,
    /// and a note-on that would sound before the latest note-on or note-off of its key is stamped
    /// with that, so the presses and releases of one key never overtake each other. `copied` is
    /// whether Send MIDI copies the event's channel.
    pub(super) fn admit(
        &mut self,
        audio: bool,
        copied: bool,
        event: &MusicalEvent,
        now: Duration,
        at: &mut Option<Instant>,
        host_now: Instant,
    ) -> bool {
        let (key, admitted) = match *event {
            MusicalEvent::NoteOn {
                channel,
                note,
                duration_ms,
                ..
            } => {
                let until = duration_ms.map_or(Duration::MAX, |duration_ms| {
                    now.saturating_add(Duration::from_millis(u64::from(duration_ms)))
                });
                let sounding = self.until.entry((audio, channel, note)).or_insert(until);
                *sounding = (*sounding).max(until);
                ((audio, channel, note), true)
            }
            MusicalEvent::NoteOff { channel, note } => {
                let key = (audio, channel, note);
                match self.until.remove(&key) {
                    Some(until) => (key, until > now),
                    None => return false,
                }
            }
            MusicalEvent::Cc { .. } => return true,
        };
        if !admitted {
            return false;
        }
        let pressing = matches!(event, MusicalEvent::NoteOn { .. });
        // While Send MIDI copies the channel, a copy and a MIDI Inst. note share its channel and
        // pitch on the wire, so neither a sequenced press nor release sounds before the other
        // lane's latest press: the sender sends by stamp, and one ahead of an earlier press would
        // end the key before that press sounds and take its end along, leaving it sounding. A live
        // press waits for it in its own lane's order instead; a press no longer kept sounded by
        // now, as `keep_order` forgets one.
        let shared = (!audio, key.1, key.2);
        let pressed = self.latest.get(&shared).map_or(host_now, |times| times.0);
        if copied && pressed > at.unwrap_or(host_now) {
            match at {
                Some(at) => *at = pressed,
                None if pressing => {
                    let own = self.latest.entry(key).or_insert((host_now, host_now));
                    own.0 = own.0.max(pressed);
                }
                None => {}
            }
        }
        keep_order(&mut self.latest, key, pressing, at, host_now);
        true
    }

    /// Orders a Drum or Sampler tile's hits and releases as `admit` orders notes: a release never
    /// sounds before the latest hit of its slot, voice and tile, one sent ahead of its pulse, nor
    /// a hit before its latest release.
    pub(super) fn order_pad_event(
        &mut self,
        event: &PadEvent,
        at: &mut Option<Instant>,
        host_now: Instant,
    ) {
        let (key, pressing) = match *event {
            PadEvent::Hit(TileHit {
                instrument_slot,
                voice,
                tile,
                ..
            }) => ((instrument_slot, voice, tile), true),
            PadEvent::Release {
                instrument_slot,
                voice,
                tile,
            } => ((instrument_slot, voice, tile), false),
        };
        keep_order(&mut self.latest_pad_events, key, pressing, at, host_now);
    }

    /// Orders a Send MIDI copy's note-on or note-off that `admit` does not see, as it orders the
    /// internal note it copies, by the latest press and release of its key.
    pub(super) fn order_copy(
        &mut self,
        event: &MusicalEvent,
        at: &mut Option<Instant>,
        host_now: Instant,
    ) {
        if let MusicalEvent::NoteOn { channel, note, .. }
        | MusicalEvent::NoteOff { channel, note } = *event
        {
            let pressing = matches!(event, MusicalEvent::NoteOn { .. });
            keep_order(
                &mut self.latest,
                (true, channel, note),
                pressing,
                at,
                host_now,
            );
        }
    }

    /// Records that a note's scheduled note-off went out stamped `at`, so a later press of its key
    /// sounds no earlier: on the MIDI lane, and on the internal lane too while Send MIDI copies
    /// that channel, as a copy and a MIDI Inst. then share a channel and pitch on the wire.
    pub(super) fn note_off_sent(&mut self, channel: u8, note: u8, at: Instant, copied: bool) {
        for audio in [false, true].into_iter().take(1 + usize::from(copied)) {
            let times = self
                .latest
                .entry((audio, channel, note))
                .or_insert((at, at));
            times.1 = times.1.max(at);
        }
    }

    pub(super) fn clear(&mut self) {
        self.until.clear();
        self.latest.clear();
        self.latest_pad_events.clear();
    }
}

/// Moves a press or release of `key` stamped `at`, or unstamped at `host_now`, to the latest
/// press of that key, a press also to its latest release, when it would sound before it, and
/// records when it sounds.
fn keep_order<K: Ord + Copy>(
    latest: &mut BTreeMap<K, (Instant, Instant)>,
    key: K,
    pressing: bool,
    at: &mut Option<Instant>,
    host_now: Instant,
) {
    let sounds_at = at.unwrap_or(host_now);
    let times = latest.entry(key).or_insert((host_now, host_now));
    // A press also waits for a press of its key still to sound, live or sent ahead before the
    // tempo rose, so its end never leaves that one sounding.
    let floor = if pressing {
        times.0.max(times.1)
    } else {
        times.0
    };
    if floor > sounds_at {
        *at = Some(floor);
    }
    let sounds_at = floor.max(sounds_at);
    if pressing {
        times.0 = times.0.max(sounds_at);
    } else {
        times.1 = times.1.max(sounds_at);
    }
    // A key whose presses and releases all sounded already orders nothing to come.
    if times.0.max(times.1) <= host_now {
        latest.remove(&key);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MS: Duration = Duration::from_millis(1);

    fn admit(notes: &mut SoundingNotes, audio: bool, event: &MusicalEvent, now: Duration) -> bool {
        notes.admit(audio, false, event, now, &mut None, Instant::now())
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
                false,
                &note_on(None),
                Duration::ZERO,
                &mut Some(struck),
                host_now,
            );
            let mut at = off_at;
            assert!(notes.admit(true, false, &NOTE_OFF, Duration::ZERO, &mut at, host_now));
            assert_eq!(at, Some(struck), "{off_at:?}");
        }
        let mut notes = SoundingNotes::default();
        notes.admit(
            true,
            false,
            &note_on(None),
            Duration::ZERO,
            &mut None,
            host_now,
        );
        let mut at = None;
        assert!(notes.admit(
            true,
            false,
            &NOTE_OFF,
            Duration::ZERO,
            &mut at,
            host_now + MS
        ));
        assert_eq!(
            at, None,
            "a note-on already sounding leaves the note-off unstamped"
        );
    }

    /// A note-off moved to a note-on sent ahead holds back the next press of its key too, so it
    /// cannot cut the new note; another key is not held back.
    #[test]
    fn a_press_never_sounds_before_its_keys_latest_note_off() {
        let host_now = Instant::now();
        let struck = host_now + MS * 15;
        let mut notes = SoundingNotes::default();
        notes.admit(
            true,
            false,
            &note_on(None),
            Duration::ZERO,
            &mut Some(struck),
            host_now,
        );
        notes.admit(true, false, &NOTE_OFF, Duration::ZERO, &mut None, host_now);
        let mut at = None;
        notes.admit(
            true,
            false,
            &note_on(None),
            Duration::ZERO,
            &mut at,
            host_now,
        );
        assert_eq!(at, Some(struck));
        let other = MusicalEvent::NoteOn {
            channel: 1,
            note: 61,
            velocity: 100,
            duration_ms: None,
        };
        let mut at = None;
        notes.admit(true, false, &other, Duration::ZERO, &mut at, host_now);
        assert_eq!(at, None);
    }

    /// A live press of a key whose sequenced One-Shot note-on still waits for its stamp sounds
    /// with it, not before it, so the key sends no note-on, note-on, note-off.
    #[test]
    fn a_press_never_sounds_before_its_keys_waiting_note_on() {
        let host_now = Instant::now();
        let struck = host_now + MS * 15;
        let mut notes = SoundingNotes::default();
        notes.admit(
            true,
            false,
            &note_on(Some(100)),
            Duration::ZERO,
            &mut Some(struck),
            host_now,
        );
        let mut at = None;
        notes.admit(
            true,
            false,
            &note_on(Some(100)),
            Duration::ZERO,
            &mut at,
            host_now,
        );
        assert_eq!(at, Some(struck));
    }

    /// On a channel Send MIDI copies, a live MIDI press waits for the later of the copy's
    /// waiting note-on and its own lane's, whichever lane's comes first.
    #[test]
    fn a_live_press_waits_for_the_later_waiting_note_on_of_both_lanes() {
        let host_now = Instant::now();
        for (copy, own) in [(MS * 10, MS * 20), (MS * 20, MS * 10)] {
            let mut notes = SoundingNotes::default();
            for (audio, after) in [(true, copy), (false, own)] {
                let mut at = Some(host_now + after);
                notes.admit(
                    audio,
                    true,
                    &note_on(Some(100)),
                    Duration::ZERO,
                    &mut at,
                    host_now,
                );
            }
            let mut at = None;
            notes.admit(
                false,
                true,
                &note_on(Some(100)),
                Duration::ZERO,
                &mut at,
                host_now,
            );
            assert_eq!(at, Some(host_now + MS * 20));
        }
    }

    /// A Send MIDI copy and a MIDI Inst. can share a channel and pitch: a scheduled note-off
    /// sent on either lane holds back a press of that key on both, so it cannot cut the new note.
    #[test]
    fn a_note_off_sent_on_one_lane_holds_back_a_press_on_the_other() {
        let host_now = Instant::now();
        let ended = host_now + MS * 15;
        let pressed = host_now + MS * 10;
        for (audio, copied, floored) in [
            (true, true, true),
            (false, true, true),
            (false, false, true),
            (true, false, false),
        ] {
            let mut notes = SoundingNotes::default();
            notes.note_off_sent(1, 60, ended, copied);
            let mut at = Some(pressed);
            notes.admit(
                audio,
                false,
                &note_on(None),
                Duration::ZERO,
                &mut at,
                host_now,
            );
            let expected = if floored { ended } else { pressed };
            assert_eq!(
                at,
                Some(expected),
                "press on audio {audio}, copied {copied}"
            );
        }
    }
}
