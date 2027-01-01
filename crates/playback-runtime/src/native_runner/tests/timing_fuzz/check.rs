//! Compares the runner with the model after every call: the settings and what waits, each part's next
//! step, the line and the count, every tile of the Launch page, and what sounded (see `sound`).

use super::act::Scan;
use super::layer::{Does, Layer, BEHAVIOR, LINE};
use super::line::pass_len;
use super::rig::Rig;
use super::song::State;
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
pub(super) use same;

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
            same!(
                0,
                "next warped pulse",
                transport.unplayed_pulse,
                song.next_place
            );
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
}

/// What the runner's world counts, against the model's.
fn check_count(index: usize, state: &Played, layer: &Layer) -> Result<(), String> {
    match (state, layer.world) {
        (Played::Looper(state), World::Loop { len, at }) => {
            let there = [state.length_steps as u64, state.step_index as u64];
            same!(index, "loop length and step", there, [len, at]);
        }
        (Played::Pattern(state), World::Pattern { number, count }) => {
            let there = [u64::from(state.seed), state.phase];
            same!(index, "pattern and step", there, [number, count]);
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
