//! What sounded in an act against what the docs say: every strike of every layer, each at its own time and
//! from its own event. Each event of a layer plays another instrument, and the layers that share one
//! play other notes on it, so a strike says which layer played which event of which tile.
//!
//! Only on a layer that scans is each strike held against what the docs say. One that does not scan plays
//! what its behavior says of its tiles, which this model does not know: there the check is that it sounds
//! only on its steps, strikes no note twice at once, and ends its notes where the docs say.

use super::check::same;
use super::line::{lane_notes, tiles, SPAN};
use super::model::Step;
use super::rig::Rig;
use super::song::BEAT;
use super::world::World;
use super::*;
use platform_core::NativeBehaviorState as Played;
use Event::{Off, On, Stays};

/// What a scan line finds on a tile, or a behavior says of it.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub(super) enum Event {
    On,
    Stays,
    Off,
}

/// The tiles a scan line read last, by their place along it, where they are known.
pub(super) type Lanes = [Option<bool>; SPAN];

/// A note-on: the layer, nanoseconds after the first pulse of the call, the event and the note.
pub(super) type Strike = (usize, f64, Event, u8);

/// Three of eight instruments a layer leaves two layers on one, which these notes keep apart.
const NOTES_EACH: u8 = 32;

fn instrument(layer: usize, event: Event) -> usize {
    (layer + event as usize) % LAYER_COUNT
}

fn first_note(layer: usize) -> u8 {
    (layer % 4) as u8 * NOTES_EACH
}

/// Has each event of layer `layer` strike a key no other event and no other layer strikes.
pub(super) fn play_on_its_own_keys(layer: usize, link: &mut NativeLinkLayer) {
    let rows = [
        (&mut link.activate, On),
        (&mut link.stable, Stays),
        (&mut link.deactivate, Off),
    ];
    for (row, event) in rows {
        row.action = TriggerAction::NoteOn;
        row.slot = instrument(layer, event);
    }
    link.scale = "chromatic".into();
    (link.lowest_note, link.highest_note) = (0, 127);
    link.starting_note = first_note(layer);
    (link.x_steps, link.y_steps) = (1, 3);
}

fn event_of(was: bool, now: bool) -> Option<Event> {
    match (was, now) {
        (false, true) => Some(On),
        (true, true) => Some(Stays),
        (true, false) => Some(Off),
        (false, false) => None,
    }
}

/// What the docs say of the strikes of one step.
enum Expected {
    /// The note of each place along the line, whether the line read it lit one step before, where that
    /// is known, and whether it is lit now.
    Lanes(Vec<(u8, Option<bool>, bool)>),
    Nothing,
    /// Only a look at the world after it would tell, and another step or a restart came since.
    Unknown,
}

impl Rig {
    pub(super) fn check_sound(&mut self) -> Result<(), String> {
        let steps = std::mem::take(&mut self.model.steps);
        let expected = steps.iter().map(|step| self.expected(step, &steps));
        let expected = expected.collect::<Vec<_>>();
        let result = self.compare(steps.iter().zip(expected).collect());
        self.model.steps = steps;
        result?;
        self.check_ends()
    }

    /// What has a layer's line forget the tiles it read ends its notes too: none sounds on until the
    /// layer's next step.
    fn check_ends(&mut self) -> Result<(), String> {
        for message in &self.heard {
            let RunnerMessage::MusicalEvents { events } = message else {
                continue;
            };
            for event in events {
                match *event {
                    MusicalEvent::NoteOn { channel, note, .. } => {
                        self.down.insert((channel, note));
                    }
                    MusicalEvent::NoteOff { channel, note } => {
                        self.down.remove(&(channel, note));
                    }
                    MusicalEvent::Cc { .. } => {}
                }
            }
        }
        for (slot, note) in &self.down {
            let (layer, event) = striker(*slot, *note);
            if self.model.layers[layer].fresh {
                let note = note - first_note(layer);
                return Err(format!("L{} {event:?} {note} sounds on", layer + 1));
            }
        }
        Ok(())
    }

    fn compare(&self, mut steps: Vec<(&Step, Expected)>) -> Result<(), String> {
        let mut heard = self.strikes();
        while let Some((first, _)) = steps.first() {
            let (layer, nanos) = (first.layer, first.nanos);
            // On an external clock several steps of a layer can fall on one pulse.
            let (at_once, left) = (steps.into_iter())
                .partition::<Vec<_>, _>(|(one, _)| one.layer == layer && near(one.nanos, nanos));
            steps = left;
            let (now, later) = (heard.into_iter())
                .partition::<Vec<_>, _>(|one| one.0 == layer && near(one.1, nanos));
            heard = later;
            let mut struck = now.iter().map(|one| (one.2, one.3)).collect::<Vec<_>>();
            struck.sort_unstable();
            if (at_once.iter()).any(|(_, expected)| matches!(expected, Expected::Unknown)) {
                let twice = at_once.len() == 1 && struck.windows(2).any(|two| two[0] == two[1]);
                same!(layer, "a note struck twice at once", twice, false);
                continue;
            }
            let lanes = at_once.iter().flat_map(|(_, expected)| match expected {
                Expected::Lanes(lanes) => lanes.as_slice(),
                _ => &[],
            });
            let lanes = lanes.copied().collect::<Vec<_>>();
            let what = format!("notes at {nanos:.0} ns");
            if lanes.iter().all(|(_, was, _)| was.is_some()) {
                let events = lanes.iter().filter_map(|(note, was, now)| {
                    event_of(was.unwrap_or(false), *now).map(|event| (event, *note))
                });
                let mut events = events.collect::<Vec<_>>();
                events.sort_unstable();
                same!(layer, what, struck, events);
            } else {
                let on = struck.iter().filter(|(event, _)| *event != Off);
                let mut on = on.map(|(_, note)| *note).collect::<Vec<_>>();
                let lit = lanes.iter().filter(|(_, _, now)| *now);
                let mut lit = lit.map(|(note, ..)| *note).collect::<Vec<_>>();
                on.sort_unstable();
                lit.sort_unstable();
                same!(layer, what, on, lit);
            }
        }
        match heard.first() {
            None => Ok(()),
            Some((layer, nanos, event, note)) => Err(format!(
                "L{} sounds {event:?} {note} at {nanos} ns, where it has no step; its steps: {:?}",
                layer + 1,
                self.model
                    .steps
                    .iter()
                    .filter(|step| step.layer == *layer)
                    .map(|step| step.nanos)
                    .collect::<Vec<_>>()
            )),
        }
    }

    /// The note-ons of the last act.
    pub(super) fn strikes(&self) -> Vec<Strike> {
        let mut offset = 0.0;
        let mut struck = Vec::new();
        for message in &self.heard {
            match message {
                RunnerMessage::SequencedOffset { nanos } => offset = *nanos as f64,
                RunnerMessage::MusicalEvents { events } => {
                    struck.extend(events.iter().filter_map(|event| match *event {
                        MusicalEvent::NoteOn { channel, note, .. } => {
                            let (layer, event) = striker(channel, note);
                            Some((layer, offset, event, note - first_note(layer)))
                        }
                        _ => None,
                    }));
                }
                _ => {}
            }
        }
        struck
    }

    /// What `step`, one of `steps`, strikes. Its line has then read the tiles.
    fn expected(&mut self, step: &Step, steps: &[Step]) -> Expected {
        let Some(line) = step.line else {
            return Expected::Unknown;
        };
        if step.fresh {
            self.lanes[step.layer] = [Some(false); SPAN];
        }
        let lit = self.lit(step, steps);
        let read = tiles(&step.scan, line);
        let notes = lane_notes(&step.scan, &read);
        let mut lanes = Vec::new();
        for (place, (tile, note)) in read.into_iter().zip(notes).enumerate() {
            let now = lit.as_ref().map(|lit| lit[tile]);
            let was = std::mem::replace(&mut self.lanes[step.layer][place], now);
            lanes.extend(now.map(|now| (note, was, now)));
        }
        // A read of more than a beat is a stall, which strikes nothing before its last pulse. How
        // far an external clock is behind hangs on the tempo the runner measures: beyond a beat at
        // 240 BPM its notes are not checked here.
        let last = self.model.call_pulses.saturating_sub(1);
        if self.model.song.external {
            let beat = 60e9 / 240.0;
            if f64::from(self.model.call_pulses) * self.model.song.pulse_nanos() > beat {
                return Expected::Unknown;
            }
        } else if u64::from(last) > BEAT && step.call_pulse < last {
            return Expected::Nothing;
        }
        match lit {
            Some(_) => Expected::Lanes(lanes),
            None => Expected::Unknown,
        }
    }

    /// The tiles as `step` left them, where they can still be told.
    fn lit(&self, step: &Step, steps: &[Step]) -> Option<Vec<bool>> {
        let engine = &self.runner.layers[step.layer].engine;
        let single = steps.iter().filter(|one| one.layer == step.layer).count() == 1;
        let layer = &self.model.layers[step.layer];
        match (step.world, engine.state()) {
            (World::Pages(pages), Played::Sequencer(state)) => {
                let mut page = state.pages.iter().flatten();
                let page = page.find(|page| (page.x, page.y) == pages.shown());
                Some(page.map_or(vec![false; 64], |page| page.tiles.clone()))
            }
            _ if single && (layer.world, layer.changes) == (step.world, step.changes) => {
                Some(engine.model().tiles)
            }
            _ => None,
        }
    }
}

/// The layer and the event that strike `note` on instrument `slot`.
fn striker(slot: u8, note: u8) -> (usize, Event) {
    let layers =
        (0..LAYER_COUNT).filter(|layer| first_note(*layer) == note / NOTES_EACH * NOTES_EACH);
    let mut strikers = layers.flat_map(|layer| [On, Stays, Off].map(|event| (layer, event)));
    strikers
        .find(|(layer, event)| instrument(*layer, *event) == usize::from(slot))
        .unwrap_or_else(|| panic!("no layer strikes note {note} on instrument {slot}"))
}

fn near(one: f64, other: f64) -> bool {
    (one - other).abs() < 3.0
}
