//! The model the runner is held against: the ten rules of `docs/runtime-boundaries.md`, the Launch
//! page's in `docs/menu-tree/play.md` and the timing of `docs/menu-tree/link.md`, written without a
//! look at how the runner counts. It walks every warped pulse one by one: what waits for it lands
//! first, then the behavior steps, then the scan line reads the tiles.

use super::act::{Act, By, Scan};
use super::layer::{Layer, BEHAVIOR, LINE};
use super::song::{Song, State, BAR};
use super::world::World;
use super::*;

/// A step in which a layer can sound, in the last call.
#[derive(Clone, Copy, Debug)]
pub(super) struct Step {
    pub(super) layer: usize,
    /// The clock pulse of the call it falls in, counted from its first, and when it sounds.
    pub(super) call_pulse: u32,
    pub(super) nanos: f64,
    pub(super) scan: Scan,
    /// The step of the line that reads the tiles, or none for the behavior's own step.
    pub(super) line: Option<u64>,
    /// The line compares them with dark tiles, not with those it read one step before.
    pub(super) fresh: bool,
    /// The world after it.
    pub(super) world: World,
    pub(super) changes: u64,
}

#[derive(Clone, Debug)]
pub(super) struct Model {
    pub(super) song: Song,
    pub(super) layers: Vec<Layer>,
    pub(super) launch_at: LaunchAt,
    pub(super) selected: usize,
    pub(super) steps: Vec<Step>,
    /// How many clock pulses the last call carried.
    pub(super) call_pulses: u32,
}

impl Model {
    /// Makes `act`; a pick needs `world`, as the behavior starts with the settings it had.
    pub(super) fn act(&mut self, act: Act, world: impl FnOnce() -> World) {
        self.steps.clear();
        self.call_pulses = 0;
        let (runs, place) = (self.song.runs(), self.song.next_place);
        match act {
            Act::Pulses(pulses) => {
                self.call_pulses = pulses;
                self.pulses(pulses);
            }
            Act::Rate(layer, rate) => self.layers[layer].set_rate(rate, place),
            Act::Scan(layer, edit) => self.layers[layer].edit_scan(edit, place),
            Act::LaunchAt(at) => self.launch_at = at,
            Act::Launch(layer, action, by) => self.press_launch(layer, action, by == By::All),
            Act::DirTile(layer, back, all) => self.press_dir(layer, back, all),
            Act::RateTile(layer, length, shift) => self.press_rate(layer, length, shift),
            Act::Pick(layer, behavior) => self.layers[layer].pick(behavior, world(), place),
            Act::Restart(layer) => self.layers[layer].restart(runs, place),
            Act::Setting(layer, key, value) => self.set(layer, key, value as usize),
            Act::Prepare(layer, on) => self.prepare(layer, on),
            Act::Select(layer) => self.selected = layer,
            Act::Bpm(bpm) => self.song.bpm = bpm,
            Act::Swing(a, b) => self.song.swing = (a, b),
            Act::PlayKey => match self.song.state {
                State::Stopped => self.play_from_the_start(),
                State::Paused => self.song.state = State::Playing,
                State::Playing => self.pause(),
            },
            Act::MidiContinue => match self.song.state {
                State::Stopped => self.play_from_the_start(),
                _ => self.song.state = State::Playing,
            },
            Act::MidiStart => self.play_from_the_start(),
            Act::Stop | Act::MidiStop => self.stop(),
            Act::LoadPatch => self.load_the_patch(),
            Act::SingleStep => self.step_by_hand(),
            Act::Resync => self.song.resync = true,
            Act::Sync(external) => self.song.follow(external),
        }
    }

    /// Ends every layer's notes.
    fn pause(&mut self) {
        self.song.state = State::Paused;
        for layer in &mut self.layers {
            layer.fresh = true;
        }
    }

    /// Fn + Main turned right: the selected layer plays one step at once.
    fn step_by_hand(&mut self) {
        let layer = &mut self.layers[self.selected];
        if self.song.state == State::Playing || layer.parts[layer.plays()].is_paused() {
            return;
        }
        let line = layer.scan.on.then_some(layer.parts[LINE].number);
        layer.step_by_hand();
        self.played(self.selected, 0, 0.0, line);
    }

    /// Layer `index` took a step in which it can sound.
    fn played(&mut self, index: usize, call_pulse: u32, nanos: f64, line: Option<u64>) {
        let layer = &mut self.layers[index];
        self.steps.push(Step {
            layer: index,
            call_pulse,
            nanos,
            scan: layer.scan,
            line,
            fresh: std::mem::take(&mut layer.fresh),
            world: layer.world,
            changes: layer.changes,
        });
    }

    fn set(&mut self, index: usize, key: &str, value: usize) {
        let layer = &mut self.layers[index];
        let World::Pages(pages) = &mut layer.world else {
            let before = layer.world;
            layer.world.set(key, value);
            // Another Pattern starts the world over, which ends its notes, but not those a scan line plays.
            layer.fresh |= key == "pattern" && layer.world != before && !layer.scan.on;
            return;
        };
        match key {
            "pageX" | "pageY" => {
                let as_set = pages.seen.or(layer.page.map(|(page, _)| page));
                let (x, y) = as_set.unwrap_or(pages.shown());
                let picked = if key == "pageX" {
                    (value, y)
                } else {
                    (x, value)
                };
                let page = pages.fit(picked);
                if pages.seen.is_some() {
                    pages.seen = Some(page);
                } else if picked != (x, y) {
                    self.pick_page(index, page);
                }
            }
            _ => {
                layer.world.set(key, value);
                layer.fit_the_waiting_page();
            }
        }
    }

    /// Off, with `Advance` off, the page seen takes over as a picked one does.
    fn prepare(&mut self, index: usize, on: bool) {
        let World::Pages(pages) = &mut self.layers[index].world else {
            panic!("L{index} has no pages");
        };
        if on {
            pages.seen = Some(pages.shown());
        } else if let Some(seen) = pages.seen.take().filter(|_| pages.advance == 0) {
            self.pick_page(index, seen);
        }
    }

    fn pick_page(&mut self, index: usize, page: super::world::Page) {
        let layer = &mut self.layers[index];
        let World::Pages(pages) = layer.world else {
            return;
        };
        if page == pages.shown() {
            layer.page = None;
        } else if self.song.presses_wait() {
            let moment = layer.moment(BEHAVIOR, self.launch_at, self.song.next_place);
            layer.page = Some((page, moment));
        } else {
            layer.turn_to(page);
        }
    }

    fn stop(&mut self) {
        let place = self.song.next_place;
        self.song.state = State::Stopped;
        self.song.rewind();
        for layer in &mut self.layers {
            layer.settle(place);
            layer.rewind();
        }
    }

    /// Everything that waits goes, and the pauses with it.
    fn load_the_patch(&mut self) {
        for layer in &mut self.layers {
            layer.page = None;
            layer.waits = [None; 2];
            layer.parts = Default::default();
            if let World::Pages(pages) = &mut layer.world {
                pages.seen = None;
            }
            // A patch saves no Step Rate for a layer without a behavior.
            if layer.is_empty() {
                layer.rate = 12;
            }
        }
        self.stop();
    }

    /// What waits comes, then every layer plays its first step on the downbeat, which on an
    /// external clock is its first pulse.
    fn play_from_the_start(&mut self) {
        self.rewind();
        self.song.state = State::Playing;
        if self.song.external {
            self.song.waits_for_clock = true;
        } else {
            self.play_places(0);
        }
    }

    fn rewind(&mut self) {
        let place = self.song.next_place;
        self.song.rewind();
        for layer in &mut self.layers {
            layer.land_all(place);
            layer.rewind();
        }
    }

    fn pulses(&mut self, pulses: u32) {
        if self.song.state != State::Playing {
            return;
        }
        for call_pulse in 0..pulses {
            if self.song.waits_for_clock {
                self.song.take_the_first_clock();
            } else if self.song.resync && (self.song.pulse + 1).is_multiple_of(BAR) {
                self.rewind();
            } else {
                self.song.count_pulse();
            }
            self.play_places(call_pulse);
        }
    }

    fn play_places(&mut self, call_pulse: u32) {
        while self.song.plays_now(self.song.next_place) {
            let place = self.song.next_place;
            let (at, parts) = self.song.sounds_at(place);
            let ahead = (at - (self.song.pulse * parts).min(at)) as f64 / parts as f64;
            let nanos = (f64::from(call_pulse) + ahead) * self.song.pulse_nanos();
            for index in 0..self.layers.len() {
                let layer = &mut self.layers[index];
                layer.land(place);
                let steps = layer.parts[BEHAVIOR].is_due(layer.rate, place);
                if steps {
                    layer.step();
                }
                let reads = layer.scan.on && layer.parts[LINE].is_due(layer.scan.unit, place);
                if layer.scan.on && !reads || !layer.scan.on && !steps {
                    continue;
                }
                let line = reads.then(|| layer.read());
                self.played(index, call_pulse, nanos, line);
            }
            self.song.next_place += 1;
        }
    }
}
