//! The Link Arp. A run is the notes Link delivers together on one instrument in one step, as their
//! Delay lands them: the Arp plays it round after round over the layer's steps for as long as its
//! keys are down. A key let up, or landing again in a new run, leaves its run and cuts its turns
//! still to come; the last key to go ends the run. Nothing waiting for its Delay is the Arp's.
//! A run keeps only its keys' presses as they landed: each round plays them at the layer's Arp
//! and X/Y lanes as they are when it starts, whatever edited them. A run that landed partway into
//! a step plays each later turn as far into its step.

use super::held_keys::{KeyEvent, KeyPress};
use super::link_arp_round::{run_notes, Key, RunNote};
use super::link_delay_queue::{StepOffset, StepSpan};
use super::modulation::sampler::{lane_controls, press_at_lanes};
use super::modulation::RoutedMusicalEvents;
use super::{ArpMode, InstrumentType, NativeLinkArp, NativeRunner};
use platform_core::LAYER_COUNT;

/// A layer takes new runs only while it has fewer than this going.
const RUNS_PER_LAYER: usize = 64;

/// A turn of a run due now: the key it belongs to, the controls to send before it and its press.
#[derive(Clone, Debug)]
pub(super) struct ArpTurn {
    pub(super) key: Key,
    pub(super) controls: Vec<KeyEvent>,
    pub(super) press: KeyPress,
}

impl ArpTurn {
    /// The turn `note` plays now; its controls go with it, as a turn plays once a round.
    fn of(note: &mut RunNote) -> Self {
        Self {
            key: note.key,
            controls: std::mem::take(&mut note.controls),
            press: note.press.clone(),
        }
    }

    fn into_keys(self) -> impl Iterator<Item = KeyEvent> {
        self.controls
            .into_iter()
            .chain([KeyEvent::Press(self.press)])
    }
}

/// A run going round: its keys' presses as they landed, the round it plays now with each turn's
/// offset, the round's length and the steps into it, how far into a step it landed and where its
/// turns of this step wait to play.
#[derive(Clone, Debug)]
pub(super) struct ArpRun {
    pub(super) presses: Vec<KeyPress>,
    pub(super) round: Vec<(u16, RunNote)>,
    pub(super) length: u16,
    pub(super) elapsed: u16,
    pub(super) landed: StepOffset,
    pub(super) waiting: Option<u64>,
}

impl ArpRun {
    /// The turns of the round this run plays at its current step.
    fn turns_now(&mut self) -> Vec<ArpTurn> {
        let elapsed = self.elapsed;
        self.round
            .iter_mut()
            .filter(|(offset, _)| *offset == elapsed)
            .map(|(_, note)| ArpTurn::of(note))
            .collect()
    }

    /// Takes `key` out of the run, from its presses and from the round it plays now.
    fn let_go(&mut self, lets_go: &impl Fn(&Key) -> bool) {
        self.presses
            .retain(|press| !lets_go(&(press.slot, press.pitch, press.sound.pad())));
        self.round.retain(|(_, note)| !lets_go(&note.key));
    }
}

/// How to build a round: the Arp settings, the struck slots and channels, and whether the run
/// lands now.
#[derive(Clone, Copy)]
struct RoundOf<'a> {
    arp: &'a NativeLinkArp,
    seeded: bool,
    struck: (u16, u16),
    landing: bool,
}

/// How presses land on the Arp: its settings, and how far into the step they land.
#[derive(Clone, Copy)]
struct Landing<'a> {
    arp: &'a NativeLinkArp,
    seeded: bool,
    at: StepOffset,
}

/// The Link Arp's live state: per layer its runs going and its rotating phase.
#[derive(Debug, Default)]
pub(super) struct LinkArpState {
    pub(super) runs: [Vec<ArpRun>; LAYER_COUNT],
    pub(super) rotating_phase: [usize; LAYER_COUNT],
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
        self.link_arp.runs[layer_index].clear();
        self.link_arp.rotating_phase[layer_index] = 0;
    }

    /// Moves the layer's runs one step on and returns their turns due at its start; a run that
    /// landed partway into a step waits as far into `span` for its turns. A run that finished its
    /// round starts the next one at the layer's Arp and X/Y lanes as they are now.
    pub(super) fn take_due_arp_turns(
        &mut self,
        layer_index: usize,
        span: Option<StepSpan>,
    ) -> Vec<ArpTurn> {
        let link = &self.layers[layer_index].link;
        let (arp, seeded) = (link.arp, link.seeded);
        let mut runs = std::mem::take(&mut self.link_arp.runs[layer_index]);
        if runs.is_empty() {
            return Vec::new();
        }
        let struck = self.struck_keys();
        let mut due = Vec::new();
        for run in &mut runs {
            run.elapsed = run.elapsed.saturating_add(1);
            if run.elapsed >= run.length {
                let round = RoundOf {
                    arp: &arp,
                    seeded,
                    struck,
                    landing: false,
                };
                (run.round, run.length) = self.arp_round_of(layer_index, &run.presses, round);
                run.elapsed = 0;
            }
            match span.map(|span| (span.at(run.landed), span.start())) {
                Some((at, start)) if at > start => run.waiting = Some(at),
                _ => due.extend(run.turns_now()),
            }
        }
        self.link_arp.runs[layer_index] = runs;
        due
    }

    /// The places the layer's runs wait at for their turns of this step.
    pub(super) fn waiting_arp_turns(&self, layer_index: usize) -> impl Iterator<Item = u64> + '_ {
        self.link_arp.runs[layer_index]
            .iter()
            .filter_map(|run| run.waiting)
    }

    /// The turns of the layer's runs that wait for `at`.
    pub(super) fn take_arp_turns_at(&mut self, layer_index: usize, at: u64) -> Vec<ArpTurn> {
        let mut due = Vec::new();
        for run in &mut self.link_arp.runs[layer_index] {
            if run.waiting == Some(at) {
                run.waiting = None;
                due.extend(run.turns_now());
            }
        }
        due
    }

    /// Drops the turns of the layer's runs still waiting as its next step starts.
    pub(super) fn drop_waiting_arp_turns(&mut self, layer_index: usize) {
        for run in &mut self.link_arp.runs[layer_index] {
            run.waiting = None;
        }
    }

    /// What the layer plays of the presses and releases `landed` now, with its Arp turns `due`
    /// now. While its Arp is on, a release first lets its key go, from these turns and from its
    /// run; a struck key's release (Drum, Sampler or MIDI Drum) goes on to end its hit, and a
    /// pitched one, whose turns play their Arp Length, goes no further. Each instrument's
    /// presses then start a run, `landed_at` into the step.
    pub(super) fn play_through_arp(
        &mut self,
        layer_index: usize,
        mut landed: RoutedMusicalEvents,
        due: Vec<ArpTurn>,
        landed_at: StepOffset,
    ) -> RoutedMusicalEvents {
        let link = &self.layers[layer_index].link;
        let (arp, seeded) = (link.arp, link.seeded);
        if arp.mode == ArpMode::None {
            landed
                .keys
                .extend(due.into_iter().flat_map(ArpTurn::into_keys));
        } else {
            let landing = Landing {
                arp: &arp,
                seeded,
                at: landed_at,
            };
            landed.keys = self.arpeggiate(layer_index, landed.keys, due, landing);
        }
        self.drop_muted_midi_note_ons(&mut landed);
        landed
    }

    fn arpeggiate(
        &mut self,
        layer_index: usize,
        landed: Vec<KeyEvent>,
        mut due: Vec<ArpTurn>,
        Landing { arp, seeded, at }: Landing<'_>,
    ) -> Vec<KeyEvent> {
        let struck = self.struck_keys();
        let struck_slots = struck.0;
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
        keys.extend(due.into_iter().flat_map(ArpTurn::into_keys));
        for presses in landing {
            let at_landing = RoundOf {
                arp,
                seeded,
                struck,
                landing: true,
            };
            let (mut round, length) = self.arp_round_of(layer_index, &presses, at_landing);
            keys.extend(
                round
                    .iter_mut()
                    .filter(|(offset, _)| *offset == 0)
                    .flat_map(|(_, note)| ArpTurn::of(note).into_keys()),
            );
            let runs = &mut self.link_arp.runs[layer_index];
            if runs.len() < RUNS_PER_LAYER {
                runs.push(ArpRun {
                    presses,
                    round,
                    length,
                    elapsed: 0,
                    landed: at,
                    waiting: None,
                });
            }
        }
        keys
    }

    /// One round of the run of `presses`, at the layer's X/Y lanes and `round.arp` as they are
    /// now; a landing round takes the presses as routing just laned them.
    fn arp_round_of(
        &mut self,
        layer_index: usize,
        presses: &[KeyPress],
        round: RoundOf<'_>,
    ) -> (Vec<(u16, RunNote)>, u16) {
        let sense = &self.layers[layer_index].link;
        let instruments = &self.instruments;
        // A key its slot plays nothing for now sits the round out.
        let laned = presses.iter().filter_map(|press| {
            let struck = if round.landing {
                press.clone()
            } else {
                press_at_lanes(press, instruments, sense)?
            };
            Some((struck, lane_controls(press, instruments, sense)))
        });
        let notes = run_notes(laned, round.arp, round.struck);
        self.arp_round(layer_index, notes, round.arp, round.seeded)
    }

    /// Lets every run of the layer go of the keys `lets_go` names; a run with no key left ends.
    fn let_go_of_arp_key(&mut self, layer_index: usize, lets_go: &impl Fn(&Key) -> bool) {
        let runs = &mut self.link_arp.runs[layer_index];
        for run in runs.iter_mut() {
            run.let_go(lets_go);
        }
        runs.retain(|run| !run.presses.is_empty());
    }

    /// Takes every press `drops` names out of every run; a run with no press left ends.
    pub(super) fn drop_arp_notes(&mut self, drops: impl Fn(&KeyPress) -> bool) {
        for runs in &mut self.link_arp.runs {
            for run in runs.iter_mut() {
                run.presses.retain(|press| !drops(press));
                run.round.retain(|(_, note)| !drops(&note.press));
            }
            runs.retain(|run| !run.presses.is_empty());
        }
    }

    /// What the Arp strikes, never re-pitching it, as bit masks: the Drum, Sampler and MIDI Drum
    /// slots, and the MIDI Drum channels.
    fn struck_keys(&self) -> (u16, u16) {
        let slots = self
            .instruments
            .iter()
            .enumerate()
            .filter(|(_, instrument)| {
                matches!(
                    instrument.kind,
                    InstrumentType::Drum | InstrumentType::Sampler | InstrumentType::MidiDrum
                )
            })
            .fold(0, |slots, (slot, _)| slots | 1 << slot);
        (
            slots,
            super::midi_drum::midi_drum_channels(&self.instruments),
        )
    }
}
