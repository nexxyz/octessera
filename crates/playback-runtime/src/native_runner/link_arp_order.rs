//! The order an Arp pool plays its keys in: each key with its Octaves copies up to note 127, as
//! the Arp Mode orders them, one turn at a time. A struck key (Drum, Sampler, MIDI Drum) takes no
//! Octaves copies, and its pads order by voice, then pitch.

use super::held_keys::{KeyPress, Sound};
use super::link_arp_pool::PoolKey;
use super::link_events::LinkPress;
use super::ArpMode;

/// A note of a pool's pattern: the pool key it plays, so many semitones off it (an Octaves copy
/// 12, 24 or 36 up, a Custom step its degree's distance).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct PatternNote {
    pub(super) key: usize,
    pub(super) shift: i8,
}

/// A note as it stays the same while keys join and leave: its key's pitch and pad voice, and shift.
pub(super) type NoteId = (u8, Option<u8>, i8);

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
        struck: impl Fn(u8) -> bool,
        pass: Pass,
        mut notes: Vec<PatternNote>,
    ) -> Self {
        notes.clear();
        notes.extend(keys.iter().enumerate().flat_map(|(key, pooled)| {
            let octaves = if struck(pooled.press.key.slot) {
                0
            } else {
                pass.octaves
            };
            // A copy that would rise above the top note is left out.
            let top = order_of(&pooled.press).max(u16::from(pooled.press.key.note));
            (0..=octaves)
                .take_while(move |octave| *octave == 0 || top + 12 * u16::from(*octave) <= 127)
                .map(move |octave| PatternNote {
                    key,
                    shift: 12 * octave as i8,
                })
        }));
        match pass.mode {
            ArpMode::None | ArpMode::Direct | ArpMode::Strum => {}
            mode => notes.sort_unstable_by_key(|note| {
                (rank(mode, &keys[note.key].press, note.shift), note.key)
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
        Some((press.key.note, press.sound.pad_voice(), note.shift))
    }

    /// Where the note turn `place` starts with sorts, as `rank` has it.
    pub(super) fn rank_at(&self, keys: &[PoolKey], place: usize) -> Option<(i32, i8)> {
        let note = self.turn(place).first()?;
        Some(rank(self.mode, &keys[note.key].press, note.shift))
    }

    /// The first turn that starts with note `id`, or with `last` the last one, as on Bounce's way
    /// down.
    pub(super) fn place_of(&self, keys: &[PoolKey], id: NoteId, last: bool) -> Option<usize> {
        let mut places = (0..self.turns()).filter(|place| self.id_at(keys, *place) == Some(id));
        if last {
            places.next_back()
        } else {
            places.next()
        }
    }
}

/// Where a key sorts: a pitched one by its note, a pad by its voice, then pitch, above every note.
pub(super) fn order_of(press: &LinkPress) -> u16 {
    match &press.sound {
        Sound::Audio { note, .. } | Sound::Midi { note, .. } => u16::from(*note),
        Sound::Drum(hit) | Sound::Sample(hit) => {
            (u16::from(hit.voice) + 2) * 128 + u16::from(press.key.note)
        }
    }
}

/// Where the note of `press` `shift` semitones up sorts before `mode` orders it, the key that
/// joined first going first on a tie: Octave Spread by its key, then the copy, the others by its
/// note.
pub(super) fn rank(mode: ArpMode, press: &LinkPress, shift: i8) -> (i32, i8) {
    let order = i32::from(order_of(press));
    match mode {
        ArpMode::OctaveSpread => (order, shift),
        _ => (order + i32::from(shift), shift),
    }
}

/// Moves `key` and its `sound` `shift` semitones, kept to notes 0..=127.
pub(super) fn shift_key((key, sound): (&mut KeyPress, &mut Sound), shift: i8) {
    let shift = |note: u8| note.saturating_add_signed(shift).min(127);
    key.note = shift(key.note);
    if let Some(note) = sound.note_mut() {
        *note = shift(*note);
    }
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
