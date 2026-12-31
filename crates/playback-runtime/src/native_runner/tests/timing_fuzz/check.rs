//! Compares the runner with the model after every call: the settings and what waits, each part's next
//! step, the line and the count, every tile of the Launch page, and what sounded, each note at its own
//! time.

use super::act::Scan;
use super::layer::{Does, Layer, BEHAVIOR, LINE};
use super::line::{note, pass_len, tiles};
use super::model::Step;
use super::rig::Rig;
use super::song::{State, BEAT};
use super::world::World;
use super::*;
use crate::native_runner::launch::PartAction;
use crate::native_runner::led_color::LedColor;
use crate::timing_units::note_unit_to_pulses;
use platform_core::NativeBehaviorState as Played;

macro_rules! same {
    ($layer:expr, $what:expr, $runner:expr, $model:expr) => {
        let (runner, model) = ($runner, $model);
        if runner != model {
            return Err(format!(
                "L{} {}: the runner has {runner:?}, the docs say {model:?}",
                $layer + 1,
                $what
            ));
        }
    };
}

fn scan_of(link: &NativeLinkLayer) -> Scan {
    Scan {
        on: link.scan_mode == ScanMode::Scanning,
        columns: link.scan_axis == ScanAxis::Columns,
        unit: u64::from(note_unit_to_pulses(&link.scan_unit)),
        dir: link.scan_direction,
        sections: usize::from(link.scan_sections),
        repeat: link.scan_mapping == ScanMapping::Repeat,
    }
}

fn does(action: PartAction) -> Does {
    match action {
        PartAction::Pause => Does::Pause,
        PartAction::GoOn => Does::GoOn,
        PartAction::Restart => Does::Restart,
        PartAction::Sync => Does::Sync,
        PartAction::Rate(pulses) => Does::Rate(u64::from(pulses)),
        PartAction::Turn(dir) => Does::Turn(dir),
    }
}

impl Rig {
    pub(super) fn check(&mut self) -> Result<(), String> {
        let song = self.model.song;
        let transport = &self.runner.transport;
        let state = match transport.transport {
            RuntimeTransportState::Stopped => State::Stopped,
            RuntimeTransportState::Paused => State::Paused,
            _ => State::Playing,
        };
        same!(0, "song state", state, song.state);
        same!(0, "song pulse", transport.current_ppqn_pulse, song.pulse);
        if song.runs() {
            let next = transport.swung_ppqn_pulse + 1;
            same!(0, "next warped pulse", next, song.next_place);
        }
        for index in 0..self.model.layers.len() {
            self.check_settings(index)?;
            if song.runs() {
                self.check_place(index)?;
            }
        }
        same!(
            0,
            "queued",
            self.runner.change_is_queued(),
            self.model.something_waits()
        );
        self.check_launch_page()?;
        self.check_sound()
    }

    fn check_settings(&self, index: usize) -> Result<(), String> {
        let (runner, layer) = (&self.runner, &self.model.layers[index]);
        let own = &runner.layers[index];
        same!(index, "scan", scan_of(&own.link), layer.scan);
        let rate = u64::from(runner.layer_step_rate_pulses(index));
        same!(index, "Step Rate", rate, layer.rate);
        let clocks = &runner.transport.layer_clocks[index];
        same!(
            index,
            "paused",
            LayerClock::ALL.map(|clock| clocks.count(clock).paused),
            [BEHAVIOR, LINE].map(|part| layer.parts[part].is_paused())
        );
        let waits = runner.play_live.waiting_presses[index];
        same!(
            index,
            "waiting presses",
            waits.map(|press| press.map(|press| (does(press.action), press.pulse))),
            layer
                .waits
                .map(|press| press.map(|press| (press.does, press.place)))
        );
        same!(index, "waiting page", own.waiting_page, layer.page);
        if let World::Pages(pages) = layer.world {
            let there = own.engine.state().pages().unwrap();
            same!(index, "page seen", there.prepared, pages.seen);
        }
        Ok(())
    }

    fn check_place(&self, index: usize) -> Result<(), String> {
        let runner = &self.runner;
        let place = self.model.song.next_place;
        let engine = &runner.layers[index].engine;
        let layer = &self.model.layers[index];
        for (part, clock) in LayerClock::ALL.into_iter().enumerate() {
            if part == LINE && !layer.scan.on {
                continue;
            }
            let from = match layer.parts[part].is_paused() {
                true => 0,
                false => place as i64,
            };
            let left = runner.next_step_pulse(index, clock) - from;
            let what = ["to the behavior's next step", "to the line's next step"][part];
            same!(index, what, left, layer.left(part, place));
        }
        if layer.scan.on {
            let line = engine.interpretation_tick() as u64;
            let pass = pass_len(&layer.scan);
            same!(index, "line", line % pass, layer.parts[LINE].number % pass);
        }
        check_count(index, engine.state(), layer)
    }

    /// Every tile of the Launch page; one that blinks may be dark right now.
    fn check_launch_page(&self) -> Result<(), String> {
        let mut leds = vec![LedColor::BLACK; GRID_WIDTH * GRID_HEIGHT];
        self.runner.apply_play_launch_overlay(&mut leds);
        for (y, x) in (0..GRID_HEIGHT).flat_map(|y| (0..GRID_WIDTH).map(move |x| (y, x))) {
            let shown = leds[display_index(x, y)];
            let (color, blinks) = self.model.tile(x, y);
            if shown != color && !(blinks && shown == LedColor::BLACK) {
                return Err(format!(
                    "L{} Launch page column {}: it shows {shown:?}, the docs say {color:?}, blinking {blinks}",
                    y + 1,
                    x + 1
                ));
            }
        }
        Ok(())
    }

    fn check_sound(&self) -> Result<(), String> {
        let mut heard = self.strikes();
        let mut steps = self.model.steps.clone();
        while let Some(step) = steps.first().copied() {
            let slot = step.layer as u8;
            // On an external clock several steps of a layer can fall on one pulse.
            let together = |one: &Step| one.layer == step.layer && near_to(one, step.nanos);
            let (at_once, left) = steps.into_iter().partition::<Vec<_>, _>(together);
            steps = left;
            let (now, later) = heard
                .into_iter()
                .partition::<Vec<_>, _>(|one| one.0 == slot && (one.1 - step.nanos).abs() < 3.0);
            heard = later;
            let mut notes = now.iter().map(|one| one.2).collect::<Vec<_>>();
            notes.sort_unstable();
            let expected = at_once.iter().map(|step| self.expected_notes(step));
            let Some(expected) = expected.collect::<Option<Vec<_>>>() else {
                let twice = at_once.len() == 1 && notes.windows(2).any(|two| two[0] == two[1]);
                same!(step.layer, "a note struck twice at once", twice, false);
                continue;
            };
            let mut expected = expected.concat();
            expected.sort_unstable();
            same!(
                step.layer,
                format!("notes at {:.0} ns", step.nanos),
                notes,
                expected
            );
        }
        match heard.first() {
            None => Ok(()),
            Some((slot, nanos, note)) => Err(format!(
                "L{} sounds note {note} at {nanos} ns, where it has no step; its steps: {:?}",
                slot + 1,
                self.model
                    .steps
                    .iter()
                    .filter(|step| step.layer == usize::from(*slot))
                    .map(|step| step.nanos)
                    .collect::<Vec<_>>()
            )),
        }
    }

    /// The note-ons of the last call, as (slot, nanoseconds after its first pulse, note).
    fn strikes(&self) -> Vec<(u8, f64, u8)> {
        let mut offset = 0.0;
        let mut struck = Vec::new();
        for message in &self.heard {
            match message {
                RunnerMessage::SequencedOffset { nanos } => offset = *nanos as f64,
                RunnerMessage::MusicalEvents { events } => {
                    struck.extend(events.iter().filter_map(|event| match *event {
                        MusicalEvent::NoteOn { channel, note, .. } => Some((channel, offset, note)),
                        _ => None,
                    }));
                }
                _ => {}
            }
        }
        struck
    }

    /// What `step` strikes, unless only a look at the world after it would tell and another step or
    /// a restart came since.
    fn expected_notes(&self, step: &Step) -> Option<Vec<u8>> {
        let steps = &self.model.steps;
        let last = self.model.call_pulses.saturating_sub(1);
        // A read of more than a beat is a stall, which strikes nothing before its last pulse. How
        // far an external clock is behind hangs on the tempo the runner measures: beyond a beat at
        // 240 BPM its notes are not checked here.
        if self.model.song.external {
            let beat = 60e9 / 240.0;
            if f64::from(self.model.call_pulses) * self.model.song.pulse_nanos() > beat {
                return None;
            }
        } else if u64::from(last) > BEAT && step.call_pulse < last {
            return Some(Vec::new());
        }
        let line = step.line?;
        let engine = &self.runner.layers[step.layer].engine;
        let single = steps.iter().filter(|one| one.layer == step.layer).count() == 1;
        let layer = &self.model.layers[step.layer];
        let lit = match (step.world, engine.state()) {
            (World::Pages(pages), Played::Sequencer(state)) => {
                let page = state.pages.iter().flatten();
                let mut page = page.filter(|page| (page.x, page.y) == pages.shown());
                page.next()
                    .map_or(vec![false; 64], |page| page.tiles.clone())
            }
            _ if single && (layer.world, layer.changes) == (step.world, step.changes) => {
                engine.model().unwrap().tiles
            }
            _ => return None,
        };
        let line = tiles(&step.scan, line).into_iter();
        let mut notes = line
            .filter(|tile| lit[*tile])
            .map(|tile| note(&step.scan, tile))
            .collect::<Vec<_>>();
        notes.sort_unstable();
        Some(notes)
    }
}

fn near_to(step: &Step, nanos: f64) -> bool {
    (step.nanos - nanos).abs() < 3.0
}

/// What the runner's world counts, against the model's.
fn check_count(index: usize, state: &Played, layer: &Layer) -> Result<(), String> {
    match (state, layer.world) {
        (Played::Looper(state), World::Loop { len, at }) => {
            let there = [state.length_steps as u64, state.step_index as u64];
            same!(index, "loop length and step", there, [len, at]);
        }
        (Played::Pattern(state), World::Pattern { count }) => {
            same!(index, "pattern step", state.phase, count);
        }
        (Played::Raindrops(state), World::Interval { len, count }) => {
            let there = state.tick_counter as u64 % len.max(1);
            same!(index, "Interval step", there, count % len.max(1));
        }
        (Played::Sequencer(state), World::Pages(pages)) => {
            same!(index, "page", (state.page_x, state.page_y), pages.shown());
            let round = pages.advance.max(1);
            let there = state.tick_counter as u64 % round;
            same!(index, "steps to the next page", there, pages.count % round);
        }
        (Played::Keys(_), World::Keys) => {}
        (Played::Volumes(_) | Played::Waveform(_), World::Heard { .. }) => {}
        (Played::None(_), World::Still) => {}
        (state, world) => {
            return Err(format!("L{} plays {state:?}, not {world:?}", index + 1));
        }
    }
    Ok(())
}
