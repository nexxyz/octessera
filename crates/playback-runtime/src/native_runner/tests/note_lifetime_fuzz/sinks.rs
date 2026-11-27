//! What the fuzz's sinks heard: every start and end of a held note, looping pad or One-Shot.

use super::super::*;
use std::collections::{BTreeMap, BTreeSet};

/// What the sinks heard, one line per call that sounded anything, how many starts of each held
/// note and looping pad have not ended yet, which One-Shot voices an end may still cut, the
/// starts per instrument type, how many ends cut a One-Shot, every end that found nothing left to
/// end and every held note that ended in the call that started it, outside the calls that drain.
#[derive(Default)]
pub(super) struct Sinks {
    pub(super) lines: Vec<String>,
    open: BTreeMap<String, usize>,
    finite: BTreeMap<String, usize>,
    pub(super) starts: BTreeMap<String, usize>,
    pub(super) cuts: usize,
    extra_ends: Vec<String>,
    born_cut: Vec<String>,
    /// When the next call's births are watched, the voices held keys shared before it.
    pub(super) watch_births: Option<Shared>,
}

/// The voices held keys share before a call: those two or more held keys sound, and those of
/// held keys from another Play Transpose, whose voice a new key may take up.
pub(super) struct Shared {
    pub(super) shared: BTreeSet<String>,
    pub(super) transposed: BTreeSet<String>,
}

/// The held notes a watched call started, those of them it ended since and did not strike again,
/// and every voice it ended.
struct Born {
    watched: Option<Shared>,
    started: BTreeSet<String>,
    cut: BTreeSet<String>,
    ended: BTreeSet<String>,
}

impl Born {
    /// A start is a birth unless the call ended its voice first while another held key shared it:
    /// that release ended both keys, and this start sounds the other one again; nor on the voice
    /// of a held key from another Play Transpose, whose strike or release ends a new key that took
    /// it up.
    fn start(&mut self, voice: &str, holds: bool) {
        let Some(Shared { shared, transposed }) = &self.watched else {
            return;
        };
        if holds {
            self.cut.remove(voice);
            let shared_again = self.ended.contains(voice) && shared.contains(voice);
            if !shared_again && !transposed.contains(voice) {
                self.started.insert(voice.into());
            }
        }
    }
}

impl Sinks {
    /// Hears one call. With `watch_births` set, every held note that starts within the call and
    /// ends after that in it, unless the call strikes it again, is a note cut at birth, whether or
    /// not its voice sounded before, a Hold strike included, which ends a held key and sounds it
    /// again. Only a voice two held keys shared before the call may end, sound and end again, and
    /// a swung group after an offset marker sounds later than what came before. Changes, transport and Notes In may drain what they start, so they are
    /// not watched, nor is a call that drains a layer.
    pub(super) fn hear(&mut self, runner: &NativeRunner, at: &str, messages: &[RunnerMessage]) {
        let watched = self
            .watch_births
            .take()
            .filter(|_| !at.contains(['*', '!']));
        let mut born = Born {
            watched,
            started: BTreeSet::new(),
            cut: BTreeSet::new(),
            ended: BTreeSet::new(),
        };
        let mut words = Vec::new();
        for message in messages {
            match message {
                RunnerMessage::MusicalEvents { events } => {
                    for event in events {
                        let slot = match event {
                            MusicalEvent::NoteOn { channel, .. } => Some(*channel),
                            _ => None,
                        };
                        let kind = slot.and_then(|slot| kind_of(runner, slot));
                        let holds = slot.is_some_and(|slot| holds_keys_on(runner, slot));
                        words.push(self.note(event, "a", (kind, holds), at, &mut born));
                    }
                }
                RunnerMessage::MidiEvents { events } => {
                    let sound = (Some(InstrumentType::Midi), true);
                    for event in events {
                        words.push(self.note(event, "m", sound, at, &mut born));
                    }
                }
                RunnerMessage::TileHits { hits } => {
                    for hit in hits {
                        let voice = format!("t{}.{}.{}", hit.instrument_slot, hit.voice, hit.tile);
                        let kind = kind_of(runner, hit.instrument_slot);
                        if hit.velocity == 0 {
                            self.end(&voice, at, &mut born);
                        } else {
                            let holds = holds_keys_on(runner, hit.instrument_slot);
                            born.start(&voice, holds);
                            self.start(&voice, holds, kind);
                        }
                        words.push(format!("{voice}.{}", hit.velocity));
                    }
                }
                // A swung group sounds later than what came before it in the call.
                RunnerMessage::SequencedOffset { nanos } => {
                    born.started.clear();
                    words.push(format!("@{nanos}"));
                }
                _ => {}
            }
        }
        self.born_cut
            .extend(born.cut.into_iter().map(|voice| format!("{at}: {voice}")));
        if !words.is_empty() {
            self.lines.push(format!("{at}: {}", words.join(" ")));
        }
    }

    fn note(
        &mut self,
        event: &MusicalEvent,
        lane: &str,
        (kind, holds): (Option<InstrumentType>, bool),
        at: &str,
        born: &mut Born,
    ) -> String {
        match *event {
            MusicalEvent::NoteOn {
                channel,
                note,
                velocity,
                duration_ms,
            } => {
                let voice = format!("{lane}{channel}.{note}");
                let holds = holds && duration_ms.is_none();
                born.start(&voice, holds);
                self.start(&voice, holds, kind);
                let length = duration_ms.map_or("h".to_string(), |ms| ms.to_string());
                format!("+{voice}.{velocity}.{length}")
            }
            MusicalEvent::NoteOff { channel, note } => {
                let voice = format!("{lane}{channel}.{note}");
                self.end(&voice, at, born);
                format!("-{voice}")
            }
            MusicalEvent::Cc { .. } => String::new(),
        }
    }

    /// A held start waits for its end; a One-Shot start leaves its voice one end to cut it, as a
    /// strike forgets the key that sounded the voice before.
    fn start(&mut self, voice: &str, holds: bool, kind: Option<InstrumentType>) {
        if holds {
            *self.open.entry(voice.into()).or_default() += 1;
        } else {
            self.finite.insert(voice.into(), 1);
        }
        let kind = kind.map_or("none".into(), |kind| format!("{kind:?}"));
        *self.starts.entry(kind).or_default() += 1;
    }

    /// One end ends one held start, or else cuts the voice's One-Shot; with neither left it is a
    /// doubled end. A held start it ends in the same call may have been cut at birth.
    fn end(&mut self, voice: &str, at: &str, born: &mut Born) {
        if born.started.contains(voice) {
            born.cut.insert(voice.into());
        }
        born.ended.insert(voice.into());
        if let Some(count) = self.open.get_mut(voice).filter(|count| **count > 0) {
            *count -= 1;
        } else if let Some(count) = self.finite.get_mut(voice).filter(|count| **count > 0) {
            *count -= 1;
            self.cuts += 1;
        } else {
            self.extra_ends.push(format!("{at}: {voice}"));
        }
    }

    /// Takes back the cut a One-Shot voice still had once no key remembers it: its key was
    /// struck again or forgotten, so no end can come for it any more.
    /// How many starts of `voice` have not ended yet.
    pub(super) fn open_count(&self, voice: &str) -> usize {
        self.open.get(voice).copied().unwrap_or(0)
    }

    pub(super) fn forget_one_shots(&mut self, remembered: &BTreeSet<String>) {
        self.finite
            .retain(|voice, count| *count > 0 && remembered.contains(voice));
    }

    pub(super) fn assert_all_ended(&self, seed: u64) {
        let open = self
            .open
            .iter()
            .filter(|(_, count)| **count > 0)
            .collect::<Vec<_>>();
        assert!(
            open.is_empty(),
            "seed {seed}: notes still sounding: {open:?}"
        );
        assert!(
            self.born_cut.is_empty(),
            "seed {seed}: held notes ended as they started: {:?}",
            self.born_cut
        );
        assert!(
            self.extra_ends.is_empty(),
            "seed {seed}: ends of nothing sounding: {:?}",
            self.extra_ends
        );
    }
}

fn kind_of(runner: &NativeRunner, slot: u8) -> Option<InstrumentType> {
    runner
        .instruments
        .get(usize::from(slot))
        .map(|instrument| instrument.kind)
}

/// Whether `slot` holds a pressed key until its release: a Hold instrument that is no Drum. A
/// One-Shot note with no length of its own plays its sample out.
fn holds_keys_on(runner: &NativeRunner, slot: u8) -> bool {
    runner
        .instruments
        .get(usize::from(slot))
        .is_some_and(super::super::super::modulation::sampler::holds_keys)
}
