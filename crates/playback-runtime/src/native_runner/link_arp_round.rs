//! One round of an Arp run: its notes with their Octaves copies, in the order and at the offsets
//! the Arp Mode plays them. A key on a Drum or Sampler slot and a MIDI Drum note are struck: the
//! Arp re-times them like a Drum hit, never re-pitches or re-lengthens them, so they take no
//! Octaves copies and a Sampler key stays on its sample.

use super::held_keys::{KeyEvent, KeyPress, Sound};
use super::{ArpMode, NativeLinkArp, NativeRunner};
use crate::protocol::MIN_NOTE_DURATION_MS;

/// A key as (slot, pitch, pad).
pub(super) type Key = (u8, u8, Option<u8>);

/// A note of a run: the landed note it comes from and that note's pitch, whether it is struck,
/// the key it belongs to, the controls its tile sends before it and its press.
#[derive(Clone, Debug)]
pub(super) struct RunNote {
    pub(super) source: usize,
    pub(super) base: u8,
    pub(super) struck: bool,
    pub(super) key: Key,
    pub(super) controls: Vec<KeyEvent>,
    pub(super) press: KeyPress,
}

/// The notes of a run of `presses`, each with its tile's controls: struck ones (on a
/// `struck_slots` slot or a `struck_midi` channel) as they came and each pitched one with its
/// Octaves copies.
pub(super) fn run_notes(
    presses: impl Iterator<Item = (KeyPress, Vec<KeyEvent>)>,
    arp: &NativeLinkArp,
    (struck_slots, struck_midi): (u16, u16),
) -> Vec<RunNote> {
    let struck = |press: &KeyPress| {
        struck_slots & 1 << press.slot != 0
            || matches!(press.sound, Sound::Midi { channel, .. } if struck_midi & 1 << channel != 0)
    };
    presses
        .enumerate()
        .flat_map(|(source, (press, controls))| {
            let struck = struck(&press);
            let key = (press.slot, press.pitch, press.sound.pad());
            let octaves = if struck { 0 } else { arp.octave_spread };
            let base = note_sort_key(&press);
            (0..=octaves).map(move |octave| RunNote {
                source,
                base,
                struck,
                key,
                controls: controls.clone(),
                press: if struck {
                    press.clone()
                } else {
                    finite_arp_note(octave_up(press.clone(), octave), arp)
                },
            })
        })
        .collect()
}

impl NativeRunner {
    /// One round of `notes` in the Arp Mode's order, each turn with its offset in Link steps, and
    /// the round's length; Rotating and Random turn it anew each round.
    pub(super) fn arp_round(
        &mut self,
        layer_index: usize,
        notes: Vec<RunNote>,
        arp: &NativeLinkArp,
        seeded: bool,
    ) -> (Vec<(u16, RunNote)>, u16) {
        let interval = u16::from(arp.step_interval_steps.max(1));
        let step = |index: usize| {
            if arp.mode.is_simultaneous() {
                0
            } else {
                (index as u16).saturating_mul(interval)
            }
        };
        let (struck, pitched): (Vec<_>, Vec<_>) = notes.into_iter().partition(|n| n.struck);
        let mut round = struck
            .into_iter()
            .enumerate()
            .map(|(index, note)| (step(index), note))
            .collect::<Vec<_>>();
        let ordered = self.ordered_notes(layer_index, pitched, arp.mode, seeded);
        let mut sources = Vec::new();
        round.extend(ordered.into_iter().enumerate().map(|(index, note)| {
            let offset = if arp.mode == ArpMode::Strum {
                if !sources.contains(&note.source) {
                    sources.push(note.source);
                }
                step(sources.len() - 1)
            } else {
                step(index)
            };
            (offset, note)
        }));
        // A note's Octaves copies that sound together send its controls once.
        let mut sent = Vec::new();
        for (offset, note) in &mut round {
            if sent.contains(&(*offset, note.source)) {
                note.controls.clear();
            } else if !note.controls.is_empty() {
                sent.push((*offset, note.source));
            }
        }
        let length = round
            .iter()
            .map(|(offset, _)| *offset)
            .max()
            .unwrap_or(0)
            .saturating_add(interval);
        (round, length)
    }

    fn ordered_notes(
        &mut self,
        layer_index: usize,
        mut notes: Vec<RunNote>,
        mode: ArpMode,
        seeded: bool,
    ) -> Vec<RunNote> {
        match mode {
            ArpMode::Direct | ArpMode::Strum => return notes,
            ArpMode::OctaveSpread => {
                notes.sort_by_key(|note| note.base);
                return notes;
            }
            _ => notes.sort_by_key(|note| note_sort_key(&note.press)),
        }
        match mode {
            ArpMode::Down => notes.into_iter().rev().collect(),
            ArpMode::Bounce => bounce_notes(notes),
            ArpMode::OutsideIn => outside_in_notes(notes),
            ArpMode::Rotating if !notes.is_empty() => {
                let phase = &mut self.link_arp.rotating_phase[layer_index];
                let len = notes.len();
                notes.rotate_left(*phase % len);
                *phase = phase.wrapping_add(1);
                notes
            }
            ArpMode::Random => {
                shuffle_notes(&mut notes, self.arp_random_state_mut(layer_index, seeded));
                notes
            }
            _ => notes,
        }
    }
}

fn finite_arp_note(mut press: KeyPress, arp: &NativeLinkArp) -> KeyPress {
    press.length_ms = Some(
        (u32::from(arp.note_length_ms) * u32::from(arp.gate_pct) / 100).max(MIN_NOTE_DURATION_MS),
    );
    press
}

/// `press` `octave` octaves up, as a key of that pitch.
fn octave_up(mut press: KeyPress, octave: u8) -> KeyPress {
    press.pitch = press.pitch.saturating_add(12 * octave).min(127);
    if let Some(note) = press.sound.note_mut() {
        *note = note.saturating_add(12 * octave).min(127);
    }
    press
}

fn bounce_notes(mut notes: Vec<RunNote>) -> Vec<RunNote> {
    let len = notes.len();
    if len > 2 {
        let back = notes[1..len - 1].iter().rev().cloned().collect::<Vec<_>>();
        notes.extend(back);
    }
    notes
}

fn note_sort_key(press: &KeyPress) -> u8 {
    match press.sound {
        Sound::Audio { note, .. } | Sound::Midi { note, .. } => note,
        Sound::Drum(_) | Sound::Sample(_) => 0,
    }
}

fn outside_in_notes(notes: Vec<RunNote>) -> Vec<RunNote> {
    let mut low = std::collections::VecDeque::from(notes);
    let mut out = Vec::with_capacity(low.len());
    while let Some(first) = low.pop_front() {
        out.push(first);
        if let Some(last) = low.pop_back() {
            out.push(last);
        }
    }
    out
}

fn shuffle_notes(notes: &mut [RunNote], state: &mut u32) {
    for index in (1..notes.len()).rev() {
        *state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        notes.swap(index, (*state >> 16) as usize % (index + 1));
    }
}
