//! The Link Arp. A run is the notes Link delivers together on one instrument in one step, as their
//! Delay lands them: the Arp plays it round after round over the layer's steps for as long as its
//! keys are down. A key let up, or landing again in a new run, leaves its run and cuts its turns
//! still to come; the last key to go ends the run. Nothing waiting for its Delay is the Arp's.

use super::held_keys::{KeyEvent, KeyPress};
use super::link_arp_round::{run_notes, Key, RunNote};
use super::modulation::RoutedMusicalEvents;
use super::{ArpMode, InstrumentType, NativeLinkArp, NativeRunner};
use platform_core::LAYER_COUNT;

/// A layer takes new runs only while it has fewer than this going.
const RUNS_PER_LAYER: usize = 64;

/// A turn of a run due now: the key it belongs to and its press.
#[derive(Clone, Debug)]
pub(super) struct ArpTurn {
    pub(super) key: Key,
    pub(super) press: KeyPress,
}

/// A run going round: its notes, the round it plays now with each turn's offset, the round's
/// length and the steps into it.
#[derive(Clone, Debug)]
pub(super) struct ArpRun {
    pub(super) notes: Vec<RunNote>,
    pub(super) round: Vec<(u16, RunNote)>,
    pub(super) length: u16,
    pub(super) elapsed: u16,
}

impl ArpRun {
    /// Takes `key` out of the run, from its notes and from the round it plays now.
    fn let_go(&mut self, lets_go: &impl Fn(&Key) -> bool) {
        self.notes.retain(|note| !lets_go(&note.key));
        self.round.retain(|(_, note)| !lets_go(&note.key));
    }
}

/// The Link Arp's live state: per layer its runs going and its rotating phase.
#[derive(Debug)]
pub(super) struct LinkArpState {
    pub(super) runs: Vec<Vec<ArpRun>>,
    pub(super) rotating_phase: Vec<usize>,
}

impl Default for LinkArpState {
    fn default() -> Self {
        Self {
            runs: vec![Vec::new(); LAYER_COUNT],
            rotating_phase: vec![0; LAYER_COUNT],
        }
    }
}

/// Whether a release of `slot`'s key `pitch` on `pad` lets go of `key`: with no pad, on any pad.
fn releases(slot: u8, pitch: u8, pad: Option<u8>) -> impl Fn(&Key) -> bool {
    move |key| (key.0, key.1) == (slot, pitch) && pad.is_none_or(|pad| key.2 == Some(pad))
}

impl NativeRunner {
    pub(super) fn clear_all_link_arp_state(&mut self) {
        for layer_index in 0..LAYER_COUNT {
            self.clear_link_arp_state_for_layer(layer_index);
        }
    }

    pub(super) fn clear_link_arp_state_for_layer(&mut self, layer_index: usize) {
        if let Some(runs) = self.link_arp.runs.get_mut(layer_index) {
            runs.clear();
        }
        if let Some(phase) = self.link_arp.rotating_phase.get_mut(layer_index) {
            *phase = 0;
        }
    }

    /// Moves the layer's runs one step on and returns their turns due at it; a run that finished
    /// its round starts the next one.
    pub(super) fn take_due_arp_turns(&mut self, layer_index: usize) -> Vec<ArpTurn> {
        let Some((arp, seeded)) = self
            .layers
            .get(layer_index)
            .map(|layer| (layer.link.arp, layer.link.seeded))
        else {
            return Vec::new();
        };
        let mut runs = std::mem::take(&mut self.link_arp.runs[layer_index]);
        let mut due = Vec::new();
        for run in &mut runs {
            run.elapsed = run.elapsed.saturating_add(1);
            if run.elapsed >= run.length {
                (run.round, run.length) = self.arp_round(layer_index, &run.notes, &arp, seeded);
                run.elapsed = 0;
            }
            due.extend(
                run.round
                    .iter()
                    .filter(|(offset, _)| *offset == run.elapsed)
                    .map(|(_, note)| ArpTurn {
                        key: note.key,
                        press: note.press.clone(),
                    }),
            );
        }
        self.link_arp.runs[layer_index] = runs;
        due
    }

    /// What the layer plays of the presses and releases `landed` now, with its Arp turns `due`
    /// now. While its Arp is on, a release first lets its key go, from these turns and from its
    /// run; a struck key's release (Drum, Sampler or MIDI Drum) goes on to end its hit, and a
    /// pitched one, whose turns play their Arp Length, goes no further. Each instrument's presses then start a run.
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
        let struck_slots = self.struck_slots();
        let mut landing: Vec<Vec<KeyPress>> = Vec::new();
        let mut keys = Vec::with_capacity(landed.len());
        for event in landed {
            match event {
                KeyEvent::Press(press) => {
                    let lets_go = releases(press.slot, press.pitch, press.sound.pad());
                    due.retain(|turn| !lets_go(&turn.key));
                    self.let_go_of_arp_key(layer_index, &lets_go);
                    match landing.iter_mut().find(|run| run[0].slot == press.slot) {
                        Some(run) => run.push(press),
                        None => landing.push(vec![press]),
                    }
                }
                KeyEvent::Release {
                    slot, pitch, pad, ..
                } => {
                    let lets_go = releases(slot, pitch, pad);
                    due.retain(|turn| !lets_go(&turn.key));
                    self.let_go_of_arp_key(layer_index, &lets_go);
                    if struck_slots & 1 << slot != 0 {
                        keys.push(event);
                    }
                }
                other => keys.push(other),
            }
        }
        keys.extend(due.into_iter().map(|turn| KeyEvent::Press(turn.press)));
        let struck_midi = super::midi_drum::midi_drum_channels(&self.instruments);
        for presses in landing {
            let notes = run_notes(presses, arp, struck_slots, struck_midi);
            let (round, length) = self.arp_round(layer_index, &notes, arp, seeded);
            keys.extend(
                round
                    .iter()
                    .filter(|(offset, _)| *offset == 0)
                    .map(|(_, note)| KeyEvent::Press(note.press.clone())),
            );
            if let Some(runs) = self
                .link_arp
                .runs
                .get_mut(layer_index)
                .filter(|runs| runs.len() < RUNS_PER_LAYER)
            {
                runs.push(ArpRun {
                    notes,
                    round,
                    length,
                    elapsed: 0,
                });
            }
        }
        keys
    }

    /// Lets every run of the layer go of the keys `lets_go` names; a run with no key left ends.
    fn let_go_of_arp_key(&mut self, layer_index: usize, lets_go: &impl Fn(&Key) -> bool) {
        if let Some(runs) = self.link_arp.runs.get_mut(layer_index) {
            for run in runs.iter_mut() {
                run.let_go(lets_go);
            }
            runs.retain(|run| !run.notes.is_empty());
        }
    }

    /// Takes every note `drops` names out of every run; a run with no note left ends.
    pub(super) fn drop_arp_notes(&mut self, drops: impl Fn(&KeyPress) -> bool) {
        for runs in &mut self.link_arp.runs {
            for run in runs.iter_mut() {
                run.notes.retain(|note| !drops(&note.press));
                run.round.retain(|(_, note)| !drops(&note.press));
            }
            runs.retain(|run| !run.notes.is_empty());
        }
    }

    /// The slots whose keys the Arp strikes, never re-pitching them: Drum, Sampler and MIDI Drum,
    /// as a bit mask.
    fn struck_slots(&self) -> u16 {
        self.instruments
            .iter()
            .enumerate()
            .filter(|(_, instrument)| {
                matches!(
                    instrument.kind,
                    InstrumentType::Drum | InstrumentType::Sampler | InstrumentType::MidiDrum
                )
            })
            .fold(0, |slots, (slot, _)| slots | 1 << slot)
    }
}
