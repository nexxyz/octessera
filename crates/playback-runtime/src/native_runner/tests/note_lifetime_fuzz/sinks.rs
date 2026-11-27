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
}

impl Sinks {
    pub(super) fn hear(&mut self, runner: &NativeRunner, at: &str, messages: &[RunnerMessage]) {
        let straight = runner.transport.applied_swing.is_straight();
        // Under Play Transpose two keys can share a voice, and either one's release ends it.
        let untransposed = (0..INSTRUMENT_COUNT)
            .filter(|slot| {
                (0..LAYER_COUNT).all(|layer| {
                    let link = &runner.layers[layer].link;
                    ![link.activate_slot, link.stable_slot, link.deactivate_slot].contains(slot)
                        || runner.play_transpose_offset_for_layer(layer) == 0
                })
            })
            .fold(0_u16, |slots, slot| slots | 1 << slot);
        let mut words = Vec::new();
        // The held start heard last, while nothing else came after it; changes, transport, Notes
        // In and the scheduled events may drain what they start, and under swing one pulse can
        // play two steps of a layer, the second ending what the first started.
        let mut born = (straight && !at.contains(['*', '!', '#'])).then(Vec::new);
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
                        let born = born.as_mut().filter(|_| {
                            slot.is_some_and(|slot| untransposed & 1 << slot != 0)
                                || !matches!(event, MusicalEvent::NoteOn { .. })
                        });
                        words.push(self.note(event, "a", (kind, holds), at, born));
                    }
                }
                RunnerMessage::MidiEvents { events } => {
                    let sound = (Some(InstrumentType::Midi), true);
                    for event in events {
                        words.push(self.note(event, "m", sound, at, None));
                    }
                }
                RunnerMessage::TileHits { hits } => {
                    for hit in hits {
                        let voice = format!("t{}.{}.{}", hit.instrument_slot, hit.voice, hit.tile);
                        let kind = kind_of(runner, hit.instrument_slot);
                        if hit.velocity == 0 {
                            self.end(&voice, at, born.as_deref());
                            born.iter_mut().for_each(Vec::clear);
                        } else {
                            let holds = holds_keys_on(runner, hit.instrument_slot);
                            let untransposed = untransposed & 1 << hit.instrument_slot != 0;
                            born.iter_mut().for_each(|born| {
                                born.clear();
                                if holds && untransposed {
                                    born.push(voice.clone());
                                }
                            });
                            self.start(&voice, holds, kind);
                        }
                        words.push(format!("{voice}.{}", hit.velocity));
                    }
                }
                RunnerMessage::SequencedOffset { nanos } => words.push(format!("@{nanos}")),
                _ => {}
            }
        }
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
        mut born: Option<&mut Vec<String>>,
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
                if let Some(born) = born.as_deref_mut() {
                    born.clear();
                    if holds {
                        born.push(voice.clone());
                    }
                }
                self.start(&voice, holds, kind);
                let length = duration_ms.map_or("h".to_string(), |ms| ms.to_string());
                format!("+{voice}.{velocity}.{length}")
            }
            MusicalEvent::NoteOff { channel, note } => {
                let voice = format!("{lane}{channel}.{note}");
                self.end(&voice, at, born.as_deref().map(Vec::as_slice));
                if let Some(born) = born {
                    born.clear();
                }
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
    /// doubled end. A held start it ends right after it was cut at birth.
    fn end(&mut self, voice: &str, at: &str, born: Option<&[String]>) {
        if born.is_some_and(|born| born.iter().any(|started| started == voice)) {
            self.born_cut.push(format!("{at}: {voice}"));
        }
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
