//! The Link Arp. A run is the notes Link delivers together on one instrument in one step, as their
//! Delay lands them: the Arp spreads each run over the layer's steps from there, and a key let up
//! cuts its own turns still to come. Nothing waiting for its Delay is the Arp's.

use super::held_keys::{KeyEvent, KeyPress, Sound};
use super::modulation::RoutedMusicalEvents;
use super::{ArpMode, InstrumentType, NativeLinkArp, NativeRunner};
use crate::protocol::MIN_NOTE_DURATION_MS;
use platform_core::LAYER_COUNT;

/// A key as (slot, pitch, pad).
type Key = (u8, u8, Option<u8>);

/// A layer's Arp turns still to come take new turns only while it holds fewer than this.
const TURNS_PER_LAYER: usize = 1024;

/// A note of a run still to come: the steps until it plays, the key it belongs to and its press.
#[derive(Clone, Debug)]
pub(super) struct ArpTurn {
    pub(super) remaining_steps: u16,
    key: Key,
    pub(super) press: KeyPress,
}

#[cfg(test)]
impl ArpTurn {
    /// A turn of `press`'s key, due at the next step.
    pub(super) fn of(press: KeyPress) -> Self {
        Self {
            remaining_steps: 1,
            key: (press.slot, press.pitch, press.sound.pad()),
            press,
        }
    }
}

/// The Link Arp's live state: per layer its turns still to come and its rotating phase.
#[derive(Debug)]
pub(super) struct LinkArpState {
    pub(super) turns: Vec<Vec<ArpTurn>>,
    pub(super) rotating_phase: Vec<usize>,
}

impl Default for LinkArpState {
    fn default() -> Self {
        Self {
            turns: vec![Vec::new(); LAYER_COUNT],
            rotating_phase: vec![0; LAYER_COUNT],
        }
    }
}

/// A pitched note of a run: the note of the run it copies, its pitch, its key and its press.
#[derive(Clone)]
struct RunNote {
    source: usize,
    base: u8,
    key: Key,
    press: KeyPress,
}

impl NativeRunner {
    pub(super) fn clear_all_link_arp_state(&mut self) {
        for layer_index in 0..LAYER_COUNT {
            self.clear_link_arp_state_for_layer(layer_index);
        }
    }

    pub(super) fn clear_link_arp_state_for_layer(&mut self, layer_index: usize) {
        if let Some(turns) = self.link_arp.turns.get_mut(layer_index) {
            turns.clear();
        }
        if let Some(phase) = self.link_arp.rotating_phase.get_mut(layer_index) {
            *phase = 0;
        }
    }

    /// The layer's Arp turns due at this step.
    pub(super) fn take_due_arp_turns(&mut self, layer_index: usize) -> Vec<ArpTurn> {
        let Some(turns) = self.link_arp.turns.get_mut(layer_index) else {
            return Vec::new();
        };
        let mut due = Vec::new();
        turns.retain_mut(|turn| {
            turn.remaining_steps = turn.remaining_steps.saturating_sub(1);
            if turn.remaining_steps == 0 {
                due.push(turn.clone());
                return false;
            }
            true
        });
        due
    }

    /// What the layer plays of the presses and releases `landed` now, with its Arp turns `due`
    /// now. While its Arp is on, a release first cuts its key's turns, these and those still to
    /// come; a Drum or Sampler tile's release goes on to end the tile, and a pitched one, whose
    /// turns play their Arp Length, goes no further. Each instrument's presses then start a run.
    pub(super) fn play_through_arp(
        &mut self,
        layer_index: usize,
        mut landed: RoutedMusicalEvents,
        due: Vec<ArpTurn>,
    ) -> RoutedMusicalEvents {
        let Some((arp, seeded)) = self
            .layers
            .get(layer_index)
            .map(|layer| (layer.link.arp, layer.link.seeded))
        else {
            return landed;
        };
        if arp.mode == ArpMode::None {
            landed
                .keys
                .extend(due.into_iter().map(|turn| KeyEvent::Press(turn.press)));
        } else {
            landed.keys = self.arpeggiate(layer_index, landed.keys, due, &arp, seeded);
        }
        self.drop_muted_midi_note_ons(&mut landed);
        landed
    }

    fn arpeggiate(
        &mut self,
        layer_index: usize,
        landed: Vec<KeyEvent>,
        mut due: Vec<ArpTurn>,
        arp: &NativeLinkArp,
        seeded: bool,
    ) -> Vec<KeyEvent> {
        let tile_slots = self.tile_slots();
        let struck_midi = super::midi_drum::midi_drum_channels(&self.instruments);
        let mut runs: Vec<Vec<KeyPress>> = Vec::new();
        let mut keys = Vec::with_capacity(landed.len());
        for event in landed {
            match event {
                KeyEvent::Press(press) => {
                    match runs.iter_mut().find(|run| run[0].slot == press.slot) {
                        Some(run) => run.push(press),
                        None => runs.push(vec![press]),
                    }
                }
                KeyEvent::Release {
                    slot, pitch, pad, ..
                } => {
                    let lets_go = |turn: &ArpTurn| {
                        (turn.key.0, turn.key.1) == (slot, pitch)
                            && pad.is_none_or(|pad| turn.key.2 == Some(pad))
                    };
                    due.retain(|turn| !lets_go(turn));
                    if let Some(turns) = self.link_arp.turns.get_mut(layer_index) {
                        turns.retain(|turn| !lets_go(turn));
                    }
                    if tile_slots & 1 << slot != 0 {
                        keys.push(event);
                    }
                }
                other => keys.push(other),
            }
        }
        keys.extend(due.into_iter().map(|turn| KeyEvent::Press(turn.press)));
        for run in runs {
            for (offset, key, press) in self.arp_run(layer_index, run, arp, seeded, struck_midi) {
                if offset == 0 {
                    keys.push(KeyEvent::Press(press));
                } else if let Some(turns) = self
                    .link_arp
                    .turns
                    .get_mut(layer_index)
                    .filter(|turns| turns.len() < TURNS_PER_LAYER)
                {
                    turns.push(ArpTurn {
                        remaining_steps: offset,
                        key,
                        press,
                    });
                }
            }
        }
        keys
    }

    /// The slots that play Drum or Sampler tiles, as a bit mask.
    fn tile_slots(&self) -> u16 {
        self.instruments
            .iter()
            .enumerate()
            .filter(|(_, instrument)| {
                matches!(
                    instrument.kind,
                    InstrumentType::Drum | InstrumentType::Sampler
                )
            })
            .fold(0, |slots, (slot, _)| slots | 1 << slot)
    }

    /// One run's notes, each with its offset in Link steps and its key. A Drum or Sampler tile and
    /// a MIDI Drum note are struck: the Arp re-times them like a Drum hit, never re-pitches or
    /// re-lengthens them. Each pitched note brings its Octaves copies, and the mode orders the
    /// whole set.
    fn arp_run(
        &mut self,
        layer_index: usize,
        run: Vec<KeyPress>,
        arp: &NativeLinkArp,
        seeded: bool,
        struck_midi: u16,
    ) -> Vec<(u16, Key, KeyPress)> {
        let key_of = |press: &KeyPress| (press.slot, press.pitch, press.sound.pad());
        let step = |index: usize| {
            if arp.mode.is_simultaneous() {
                0
            } else {
                (index as u16).saturating_mul(u16::from(arp.step_interval_steps))
            }
        };
        let struck = |press: &KeyPress| {
            press.sound.is_tile()
                || matches!(press.sound, Sound::Midi { channel, .. } if struck_midi & 1 << channel != 0)
        };
        let (struck, pitched): (Vec<_>, Vec<_>) = run.into_iter().partition(struck);
        let mut out = struck
            .into_iter()
            .enumerate()
            .map(|(index, press)| (step(index), key_of(&press), press))
            .collect::<Vec<_>>();
        let notes = pitched
            .into_iter()
            .enumerate()
            .flat_map(|(source, press)| {
                let (base, key) = (note_sort_key(&press), key_of(&press));
                (0..=arp.octave_spread).map(move |octave| RunNote {
                    source,
                    base,
                    key,
                    press: octave_up(press.clone(), octave),
                })
            })
            .collect::<Vec<_>>();
        let ordered = self.ordered_run(layer_index, notes, arp.mode, seeded);
        out.extend(ordered.into_iter().enumerate().map(|(index, note)| {
            let offset = if arp.mode == ArpMode::Strum {
                step(note.source)
            } else {
                step(index)
            };
            (offset, note.key, finite_arp_note(note.press, arp))
        }));
        out
    }

    fn ordered_run(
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
                let Some(phase) = self.link_arp.rotating_phase.get_mut(layer_index) else {
                    return notes;
                };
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
