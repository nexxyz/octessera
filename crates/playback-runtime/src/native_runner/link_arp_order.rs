//! The order an Arp pool plays its keys in: each key with its Octaves copies up to note 127, as
//! the Arp Mode orders them, one turn at a time. A struck key (Drum, Sampler, MIDI Drum) takes no
//! Octaves copies, and its pads order by pad, then pitch.

use super::held_keys::{KeyPress, Sound};
use super::link_arp_pool::PoolKey;
use super::ArpMode;

/// A note of a pool's pattern: the pool key it plays, so many octaves up.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct PatternNote {
    pub(super) key: usize,
    pub(super) octave: u8,
}

/// A note as it stays the same while keys join and leave: its key's pitch and pad, and octave.
pub(super) type NoteId = (u8, Option<u8>, u8);

/// How one pass of a pool's pattern goes: the Mode, Octaves, the pass's Rotating step and its
/// Random draw.
#[derive(Clone, Copy)]
pub(super) struct Pass {
    pub(super) mode: ArpMode,
    pub(super) octaves: u8,
    pub(super) rotation: usize,
    pub(super) seed: u32,
}

/// One pass of a pool's pattern: its notes in the order they play. Direct and Chord Strike play
/// every note each turn and Strum one key's notes; the other modes one note a turn.
pub(super) struct Pattern {
    notes: Vec<PatternNote>,
    mode: ArpMode,
    keys: usize,
}

impl Pattern {
    /// The pattern of `keys`, of which `struck` names the ones that take no Octaves copies, built
    /// in `notes`, a buffer `into_buffer` hands back for the next one.
    pub(super) fn of(
        keys: &[PoolKey],
        struck: impl Fn(&KeyPress) -> bool,
        pass: Pass,
        mut notes: Vec<PatternNote>,
    ) -> Self {
        notes.clear();
        notes.extend(keys.iter().enumerate().flat_map(|(key, pooled)| {
            let octaves = if struck(&pooled.press) {
                0
            } else {
                pass.octaves
            };
            // A copy that would rise above the top note is left out.
            let top = order_of(&pooled.press).max(u16::from(pooled.press.pitch));
            (0..=octaves)
                .take_while(move |octave| *octave == 0 || top + 12 * u16::from(*octave) <= 127)
                .map(move |octave| PatternNote { key, octave })
        }));
        let order = |note: &PatternNote| order_of(&keys[note.key].press);
        match pass.mode {
            ArpMode::None | ArpMode::Direct | ArpMode::Strum => {}
            ArpMode::OctaveSpread => {
                notes.sort_unstable_by_key(|note| (order(note), note.octave, note.key));
            }
            _ => notes.sort_unstable_by_key(|note| {
                (
                    order(note) + 12 * u16::from(note.octave),
                    note.octave,
                    note.key,
                )
            }),
        }
        match pass.mode {
            ArpMode::Down => notes.reverse(),
            ArpMode::Bounce => bounce(&mut notes),
            ArpMode::OutsideIn => outside_in(&mut notes),
            ArpMode::Rotating => {
                let len = notes.len().max(1);
                notes.rotate_left(pass.rotation % len);
            }
            ArpMode::Random => shuffle(&mut notes, pass.seed),
            _ => {}
        }
        Self {
            notes,
            mode: pass.mode,
            keys: keys.len(),
        }
    }

    /// The buffer the pattern was built in.
    pub(super) fn into_buffer(self) -> Vec<PatternNote> {
        self.notes
    }

    /// How many turns one pass takes.
    pub(super) fn turns(&self) -> usize {
        match self.mode {
            ArpMode::Direct | ArpMode::ChordStrike => 1,
            ArpMode::Strum => self.keys,
            _ => self.notes.len(),
        }
    }

    /// The notes turn `place` plays.
    pub(super) fn turn(&self, place: usize) -> &[PatternNote] {
        match self.mode {
            ArpMode::Direct | ArpMode::ChordStrike => &self.notes,
            ArpMode::Strum => {
                let start = self.notes.iter().position(|note| note.key == place);
                let start = start.unwrap_or(self.notes.len());
                let len = self.notes[start..]
                    .iter()
                    .take_while(|note| note.key == place)
                    .count();
                &self.notes[start..start + len]
            }
            _ => self.notes.get(place..=place).unwrap_or_default(),
        }
    }

    /// The note turn `place` starts with, as it stays while keys join and leave.
    pub(super) fn id_at(&self, keys: &[PoolKey], place: usize) -> Option<NoteId> {
        let note = self.turn(place).first()?;
        let press = &keys[note.key].press;
        Some((press.pitch, press.sound.pad(), note.octave))
    }

    /// The turn that starts with note `id` with `left` such turns from it to the pass's end, as
    /// Bounce's way up and way down; else the first such turn.
    pub(super) fn place_of(&self, keys: &[PoolKey], id: NoteId, left: usize) -> Option<usize> {
        (0..self.turns())
            .rev()
            .filter(|place| self.id_at(keys, *place) == Some(id))
            .take(left)
            .last()
    }
}

/// Where a key sorts: a pitched one by its note, a pad by pad, then pitch, above every note.
fn order_of(press: &KeyPress) -> u16 {
    match &press.sound {
        Sound::Audio { note, .. } | Sound::Midi { note, .. } => u16::from(*note),
        Sound::Drum(hit) | Sound::Sample(hit) => {
            (u16::from(hit.voice) + 2) * 128 + u16::from(press.pitch)
        }
    }
}

/// `press` `octave` octaves up, as a key of that pitch.
pub(super) fn octave_up(mut press: KeyPress, octave: u8) -> KeyPress {
    press.pitch = press.pitch.saturating_add(12 * octave).min(127);
    if let Some(note) = press.sound.note_mut() {
        *note = note.saturating_add(12 * octave).min(127);
    }
    press
}

fn bounce(notes: &mut Vec<PatternNote>) {
    let len = notes.len();
    for index in (1..len.saturating_sub(1)).rev() {
        notes.push(notes[index]);
    }
}

/// Orders sorted `notes` lowest, highest, second lowest, second highest and so on, in place.
fn outside_in(notes: &mut Vec<PatternNote>) {
    let len = notes.len();
    for index in 0..len {
        let from = if index % 2 == 0 {
            index / 2
        } else {
            len - 1 - index / 2
        };
        notes.push(notes[from]);
    }
    notes.drain(..len);
}

fn shuffle(notes: &mut [PatternNote], mut state: u32) {
    for index in (1..notes.len()).rev() {
        state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        notes.swap(index, (state >> 16) as usize % (index + 1));
    }
}
