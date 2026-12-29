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
    /// Every note with no length that a One-Shot Synth, FM, Plucked or MIDI Inst. sounded.
    lengthless: Vec<String>,
    /// Every note whose length is longer than any Gate, MIDI Drum Duration or Arp turn allows.
    too_long: Vec<String>,
    /// When the next call's births are watched, the voices held keys shared before it.
    pub(super) watch_births: Option<Holders>,
    /// When the next call sounds, in nanoseconds since the script's clock started.
    pub(super) stamp: u64,
    /// For a clock read, the swung pulse the layers had stepped to before it.
    pub(super) swung_from: Option<u64>,
    /// The bend each engine slot, its Send MIDI copy and each MIDI channel holds.
    pub(super) bends: super::bends::HeldBends,
    /// Every voice started, in order.
    pub(super) started: Vec<String>,
}

/// The held keys, as (slot, pitch, pad), that sound each voice before a call.
pub(super) type Holders = BTreeMap<String, BTreeSet<(u8, u8, Option<u8>)>>;

/// The held keys that sound each voice on `runner` now.
pub(super) fn holders(runner: &NativeRunner) -> Holders {
    let mut holders = Holders::new();
    for slot in 0..INSTRUMENT_COUNT as u8 {
        for (pitch, sound, holds, ..) in runner.held_keys.keys_of(slot) {
            if holds {
                let key = (slot, pitch, sound.pad_voice());
                holders
                    .entry(super::voice_name(&sound))
                    .or_default()
                    .insert(key);
            }
        }
    }
    holders
}

/// The held notes a watched call started, and those of them it ended since and did not strike
/// again.
struct Born {
    watched: Option<Holders>,
    started: BTreeSet<String>,
    cut: BTreeSet<String>,
}

impl Born {
    fn start(&mut self, voice: &str, holds: bool) {
        if self.watched.is_some() && holds {
            self.cut.remove(voice);
            self.started.insert(voice.into());
        }
    }
}

impl Sinks {
    /// Hears one call. With `watch_births` set, every held note that starts within the call and
    /// ends after that in it, unless the call strikes it again, is a note cut at birth, a Hold
    /// strike included, which ends a held key and sounds it again. The one exception is a voice
    /// another key held before the call and was not struck onto again: its release or strike
    /// onto another sound ends the voice for every key sharing it, by design. A swung group
    /// after an offset marker sounds later than what came before. Each line marks when the call
    /// sounds, and each offset marker when what follows it sounds. Changes, transport and Notes In
    /// may drain what they start, so they are not watched, nor is a call that drains a layer.
    pub(super) fn hear(&mut self, runner: &NativeRunner, at: &str, messages: &[RunnerMessage]) {
        let watched = self
            .watch_births
            .take()
            .filter(|_| !at.contains(['*', '!']));
        let mut born = Born {
            watched,
            started: BTreeSet::new(),
            cut: BTreeSet::new(),
        };
        self.bends.hear(messages);
        let mut words = Vec::new();
        let longest = longest_note_ms(runner, self.swung_from.take());
        for message in messages {
            let (midi, events) = match message {
                RunnerMessage::MusicalEvents { events } => (false, &events[..]),
                RunnerMessage::MidiEvents { events } => (true, &events[..]),
                _ => (false, &[][..]),
            };
            for event in events {
                let MusicalEvent::NoteOn {
                    channel,
                    note,
                    duration_ms,
                    ..
                } = *event
                else {
                    continue;
                };
                let lane = if midi { "m" } else { "a" };
                match duration_ms {
                    None if plays_one_shot(runner, midi, channel) => {
                        self.lengthless
                            .push(format!("{at}: {lane}{channel}.{note}"));
                    }
                    Some(ms) if ms > longest => {
                        self.too_long
                            .push(format!("{at}: {lane}{channel}.{note} {ms} ms"));
                    }
                    _ => {}
                }
            }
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
                    for event in events {
                        let sound = (Some(midi_kind(runner, event)), true);
                        words.push(self.note(event, "m", sound, at, &mut born));
                    }
                }
                RunnerMessage::PadEvents { events } => {
                    for event in events {
                        match event {
                            PadEvent::Hit(hit) => {
                                let slot = hit.instrument_slot;
                                let voice = format!("t{slot}.{}.{}", hit.voice, hit.pad);
                                let holds = hit.length_ms.is_none() && holds_keys_on(runner, slot);
                                born.start(&voice, holds);
                                self.start(&voice, holds, kind_of(runner, slot));
                                words.push(format!("{voice}.{}", hit.velocity));
                            }
                            PadEvent::Release {
                                instrument_slot,
                                voice,
                                pad,
                            } => {
                                let voice = format!("t{instrument_slot}.{voice}.{pad}");
                                self.end(&voice, at, &mut born);
                                words.push(format!("{voice}.off"));
                            }
                        }
                    }
                }
                // A swung group sounds later than what came before it in the call.
                RunnerMessage::SequencedOffset { nanos } => {
                    born.started.clear();
                    words.push(format!("@{}", self.stamp + nanos));
                }
                _ => {}
            }
        }
        if let Some(before) = &born.watched {
            // Another key shared the voice: one that held it before and was not struck onto it
            // again in the call, whose end or strike onto another sound ended the voice for every
            // key sharing it, by design.
            let struck = &runner.held_keys.trace.struck;
            let left = |voice: &String| {
                before.get(voice).is_some_and(|keys| {
                    keys.iter().any(|key| {
                        !struck.iter().any(|(pressed, sound)| {
                            pressed == key && super::voice_name(sound) == *voice
                        })
                    })
                })
            };
            self.born_cut.extend(
                born.cut
                    .iter()
                    .filter(|voice| !left(voice))
                    .map(|voice| format!("{at}: {voice}")),
            );
        }
        if !words.is_empty() {
            let stamp = self.stamp;
            self.lines
                .push(format!("{at}: @{stamp} {}", words.join(" ")));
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
        self.started.push(voice.into());
        let kind = kind.map_or("none".into(), |kind| format!("{kind:?}"));
        *self.starts.entry(kind).or_default() += 1;
    }

    /// One end ends one held start, or else cuts the voice's One-Shot; with neither left it is a
    /// doubled end. A held start it ends in the same call may have been cut at birth.
    fn end(&mut self, voice: &str, at: &str, born: &mut Born) {
        if born.started.contains(voice) {
            born.cut.insert(voice.into());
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

    /// How many starts of `voice` have not ended yet.
    pub(super) fn open_count(&self, voice: &str) -> usize {
        self.open.get(voice).copied().unwrap_or(0)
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
            self.lengthless.is_empty(),
            "seed {seed}: One-Shot notes with no length: {:?}",
            self.lengthless
        );
        assert!(
            self.too_long.is_empty(),
            "seed {seed}: notes longer than any Gate, Duration or Arp turn: {:?}",
            self.too_long
        );
        assert!(
            self.extra_ends.is_empty(),
            "seed {seed}: ends of nothing sounding: {:?}",
            self.extra_ends
        );
    }
}

/// Whether a note-on on `channel`, of MIDI out or of the internal instruments, plays only on
/// One-Shot Synths, FMs, Plucked or MIDI Insts., which end each note by its Gate.
fn plays_one_shot(runner: &NativeRunner, midi: bool, channel: u8) -> bool {
    let slots = runner
        .instruments
        .iter()
        .enumerate()
        .filter(|(slot, instrument)| {
            if midi {
                instrument.midi_output_channel() == Some(channel)
            } else {
                *slot == usize::from(channel)
            }
        })
        .map(|(_, instrument)| instrument)
        .collect::<Vec<_>>();
    let pitched = |kind: InstrumentType| {
        if midi {
            kind == InstrumentType::Midi
        } else {
            kind.is_pitched_voice()
        }
    };
    !slots.is_empty()
        && slots.iter().all(|instrument| {
            pitched(instrument.kind) && instrument.note_behavior == NoteBehavior::Oneshot
        })
}

/// The longest note a Link note may be given now: a slot's Gate, a MIDI Drum's Duration, or an
/// Arp turn's Gate of its Speed as swing stretches it at most, at the set tempo or the clock's.
/// A call that began at swung pulse `swung_from`, or else now, plays the turns after it.
fn longest_note_ms(runner: &NativeRunner, swung_from: Option<u64>) -> u32 {
    let tempos = [runner.clock_bpm(), runner.transport.bpm];
    let (a, b) = runner.clock_swing();
    let stretch = [(a, b), (runner.transport.swing_a, runner.transport.swing_b)]
        .map(|(a, b)| 2.0 * f64::from(a.max(b)) / f64::from(a + b))
        .into_iter()
        .fold(1.0, f64::max);
    // The swing the clock runs on until the next beat, and in a call that began before that beat
    // the one before it, which what it plays before the beat still runs on: its first half
    // beat's share of a beat.
    let (beat, before) = runner.transport.swing_before;
    let began_before = swung_from.unwrap_or(runner.transport.swung_ppqn_pulse) < beat;
    let swings = [
        Some(runner.transport.applied_swing),
        began_before.then_some(before),
    ];
    let stretch = swings.iter().flatten().fold(stretch, |stretch, swing| {
        let first_half = swing.offset_nanos(12, 0, 120.0) as f64 / 250e6;
        stretch.max(first_half).max(2.0 - first_half)
    });
    let gates = runner.instruments.iter().flat_map(|instrument| {
        let drum_gate = instrument.midi_drum.settings.gate;
        tempos
            .map(|bpm| instrument.gate_length_ms(bpm).unwrap_or(0))
            .into_iter()
            .chain(tempos.map(|bpm| {
                drum_gate
                    .length_ms(bpm, InstrumentType::MidiDrum)
                    .unwrap_or(0)
            }))
    });
    let turns = runner.layers.iter().flat_map(|layer| {
        let arp = &layer.link.arp;
        tempos.map(|bpm| {
            (arp.speed.duration(bpm).as_secs_f64() * stretch * 1000.0 * f64::from(arp.gate_pct)
                / 100.0)
                .ceil() as u32
        })
    });
    gates
        .chain(turns)
        .max()
        .unwrap_or(0)
        .max(crate::protocol::MIN_NOTE_DURATION_MS)
}

/// A MIDI out note-on's instrument type: MIDI Drum when a MIDI Drum sends on its channel.
fn midi_kind(runner: &NativeRunner, event: &MusicalEvent) -> InstrumentType {
    let channel = match event {
        MusicalEvent::NoteOn { channel, .. } | MusicalEvent::NoteOff { channel, .. } => *channel,
        MusicalEvent::Cc { channel, .. } => *channel,
    };
    let drum = runner.instruments.iter().any(|instrument| {
        instrument.kind == InstrumentType::MidiDrum
            && instrument.midi_output_channel() == Some(channel)
    });
    if drum {
        InstrumentType::MidiDrum
    } else {
        InstrumentType::Midi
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
        .is_some_and(super::super::super::note_gate::holds_keys)
}
