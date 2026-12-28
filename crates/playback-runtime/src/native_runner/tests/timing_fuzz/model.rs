//! The model the runner is held against: the timing rules of `docs/menu-tree/link.md`,
//! `docs/menu-tree/play.md`, the control spec and the user docs, written without a look at how the
//! runner counts. It walks every warped pulse one by one: what comes there lands first, then the
//! behavior steps, then the scan line reads the tiles.

use super::act::{Act, Edit, Scan, TILE_LENGTHS};
use super::layer::{Layer, Waits};
use super::song::{Song, State, BAR};
use super::world::World;
use super::*;

/// A step in which a layer can sound, or lets it pass, in the last call.
#[derive(Clone, Copy, Debug)]
pub(super) struct Step {
    pub(super) layer: usize,
    /// The clock pulse of the call it falls in, counted from its first, and when it sounds.
    pub(super) call_pulse: u32,
    pub(super) nanos: f64,
    pub(super) scan: Scan,
    /// The step of the line that reads the tiles, or none for the behavior's own step.
    pub(super) line: Option<u64>,
    /// The world after it, and whether the runner's is the same; see `same_rates_only`.
    pub(super) world: World,
    pub(super) known: bool,
    pub(super) sounds: bool,
}

#[derive(Clone, Debug)]
pub(super) struct Model {
    pub(super) song: Song,
    pub(super) layers: Vec<Layer>,
    pub(super) launch_at: ChangeAt,
    pub(super) selected: usize,
    pub(super) steps: Vec<Step>,
    /// How many clock pulses the last call carried.
    pub(super) call_pulses: u32,
    /// Known: when a change that lands shortens the step while a Sync Layer waits at `step`, and
    /// swing puts several places in one pulse, the runner lands the sync on one already past.
    pub(super) lands_in_the_past: bool,
}

/// The settings that say how long a round of a count is, the loop's Length aside.
const COUNTED: [&str; 4] = ["advanceSteps", "pagesX", "pagesY", "autoDropInterval"];

impl Model {
    /// Whether `act` can be made now: its menu row or tile is there and does something.
    pub(super) fn offers(&self, act: Act) -> bool {
        if same_rates_only() && self.needs_two_clocks(act) {
            return false;
        }
        let full = |layer: usize| !self.layers[layer].is_empty();
        let scans = |layer: usize| full(layer) && self.layers[layer].as_set().on;
        match act {
            Act::Rate(layer, _) | Act::Restart(layer) => full(layer),
            Act::Scan(layer, Edit::On(_) | Edit::ChangeAt(_)) => {
                full(layer) && !self.brings_dir_in(layer)
            }
            Act::Scan(layer, Edit::Repeat(_)) => {
                scans(layer)
                    && self.layers[layer].as_set().sections > 1
                    && !self.brings_dir_in(layer)
            }
            // Known: an edit that brings a waiting Scan Dir of the Launch page in at once, Launch At
            // being at `step` by now, does not turn the line where it is.
            Act::Scan(layer, edit)
                if self.brings_dir_in(layer) && !matches!(edit, Edit::Dir(_)) =>
            {
                false
            }
            Act::Scan(layer, _) | Act::DirTile(layer, ..) => scans(layer),
            Act::Launch(layer, LaunchAction::RestartScan, _) => scans(layer),
            Act::Launch(layer, ..) => full(layer),
            Act::RateTile(layer, length, shift) => {
                TILE_LENGTHS.contains(&length)
                    && if shift {
                        scans(layer) && !self.brings_dir_in(layer)
                    } else {
                        full(layer)
                    }
            }
            Act::Pick(layer, behavior) => self.layers[layer].behavior != behavior,
            Act::Setting(layer, key, _)
                if self.layers[layer].counted_over && COUNTED.contains(&key) =>
            {
                false
            }
            Act::Setting(layer, key, _) => match (&self.layers[layer].world, key) {
                (World::Loop { .. }, "lengthSteps")
                | (World::Interval { .. }, "autoDropInterval")
                | (World::Pattern { .. }, "cycleLength" | "pattern")
                | (World::Pages(_), "pagesX" | "pagesY") => true,
                (World::Pages(pages), "pageX") => pages.size.0 > 1,
                (World::Pages(pages), "pageY") => pages.size.1 > 1,
                (World::Pages(pages), "advanceSteps") => pages.size != (1, 1),
                _ => false,
            },
            Act::Resync => self.song.external,
            Act::Swing(..) => !self.song.waits_for_clock,
            // Known: Continue from Stopped does not rewind as Play does, so it starts after a step
            // made while stopped, on a page picked there and with the swing before the new one.
            Act::MidiContinue => !self.song.changed_while_stopped,
            // Known: nor is a step made while Play waits for its first clock taken back.
            Act::SingleStep => !self.song.waits_for_clock,
            Act::Pulses(_) => self.song.external || self.song.state == State::Playing,
            _ => true,
        }
    }

    /// Acts whose outcome hangs on clocks the runner does not have yet.
    fn needs_two_clocks(&self, act: Act) -> bool {
        let scans = |layer: usize| self.layers[layer].as_set().on;
        let turns_on_or_off = |layer: usize| self.layers[layer].playing.on != scans(layer);
        let apart = |layer: usize| !self.layers[layer].world_is_known();
        match act {
            Act::Rate(layer, _) => scans(layer),
            Act::RateTile(layer, _, shift) => {
                apart(layer) || !shift && (scans(layer) || self.layers[layer].playing.on)
            }
            Act::Launch(layer, LaunchAction::Sync, all) => {
                (0..self.layers.len()).any(|one| (all || one == layer) && apart(one))
            }
            Act::Scan(layer, Edit::On(false)) => self.layers[layer].at_launch,
            Act::DirTile(layer, _, all) => {
                (0..self.layers.len()).any(|one| (all || one == layer) && turns_on_or_off(one))
            }
            _ => false,
        }
    }

    /// The Step Rates that keep scanning layers at their Scan Unit once `act` is made.
    pub(super) fn rates_to_match(&self, act: Act) -> Vec<Act> {
        if !same_rates_only() || matches!(act, Act::Pulses(_)) {
            return Vec::new();
        }
        let mut after = self.clone();
        after.act(act, || World::Still);
        let layers = after.layers.iter().enumerate();
        layers
            .filter(|(index, _)| !self.layers[*index].is_empty())
            .filter(|(_, layer)| layer.as_set().on && layer.as_set().unit != layer.rate_as_set())
            .map(|(index, layer)| Act::Rate(index, layer.as_set().unit))
            .collect()
    }

    fn brings_dir_in(&self, layer: usize) -> bool {
        self.layers[layer].at_launch && self.launch_at == ChangeAt::Step
    }

    /// Makes `act`; a pick needs `world`, as the behavior starts with the settings it had.
    pub(super) fn act(&mut self, act: Act, world: impl FnOnce() -> World) {
        self.steps.clear();
        self.song.changed_while_stopped |= self.song.state == State::Stopped
            && (act.layer().is_some()
                || matches!(act, Act::SingleStep | Act::Swing(..) | Act::Launch(..)));
        self.call_pulses = 0;
        let (runs, place, launch_at) = (self.song.runs(), self.song.next_place, self.launch_at);
        match act {
            Act::Pulses(pulses) => {
                self.call_pulses = pulses;
                self.pulses(pulses);
            }
            Act::Rate(layer, rate) => self.layers[layer].set_rate(rate, runs, place),
            Act::Scan(layer, edit) => {
                self.layers[layer].edit_scan(edit, false, launch_at, runs, place);
            }
            Act::LaunchAt(at) => self.launch_at = at,
            Act::Launch(layer, action, all) => self.press_launch(layer, action, all),
            Act::DirTile(layer, dir, all) => self.press_dir(layer, dir, all),
            Act::RateTile(layer, length, shift) => self.press_rate(layer, length, shift),
            Act::Pick(layer, behavior) => {
                self.layers[layer].pick(behavior, world(), runs, place);
            }
            Act::Restart(layer) => self.layers[layer].restart(runs, place),
            Act::Setting(layer, key, value) => {
                self.layers[layer].world.set(key, value as usize);
            }
            Act::Select(layer) => self.selected = layer,
            Act::Bpm(bpm) => self.song.bpm = bpm,
            Act::Swing(a, b) => self.song.swing = (a, b),
            Act::PlayKey => match self.song.state {
                State::Stopped => self.play_from_the_start(),
                State::Paused => self.song.state = State::Playing,
                State::Playing => self.song.state = State::Paused,
            },
            Act::MidiContinue => match self.song.state {
                State::Stopped => self.play_from_the_start(),
                _ => self.song.state = State::Playing,
            },
            Act::MidiStart => self.play_from_the_start(),
            Act::Stop | Act::MidiStop => self.stop(),
            Act::LoadPatch => {
                self.stop();
                for layer in &mut self.layers {
                    (layer.paused, layer.frozen) = (false, false);
                    // A patch saves no Step Rate for a layer without a behavior.
                    if layer.is_empty() {
                        layer.rate = 12;
                    }
                }
            }
            Act::SingleStep => {
                let layer = &mut self.layers[self.selected];
                let still = layer.frozen && layer.world != World::Keys;
                if self.song.state != State::Playing && !still {
                    layer.line += 1;
                    layer.world.step();
                }
            }
            Act::Resync => self.song.resync = true,
        }
    }

    fn stop(&mut self) {
        self.song.state = State::Stopped;
        self.song.rewind();
        for layer in &mut self.layers {
            layer.waits = Waits::default();
            layer.start_at(0);
        }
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
            layer.land_presses(place, [true; 3]);
            layer.start_at(0);
        }
    }

    fn pulses(&mut self, pulses: u32) {
        if self.song.state != State::Playing {
            return;
        }
        for call_pulse in 0..pulses {
            if std::mem::take(&mut self.song.waits_for_clock) {
                self.song.rewind();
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
            for index in 0..self.layers.len() {
                self.land_at(index, place);
                let layer = &mut self.layers[index];
                let steps = layer.next_step == place;
                let reads = layer.playing.on && layer.next_read == place;
                let own = steps.then(|| layer.step());
                // A loop plays its own tiles under a scan too.
                let own =
                    own.filter(|_| !layer.playing.on || matches!(layer.world, World::Loop { .. }));
                let line = layer.line;
                let (line, sounds) = match (reads, own) {
                    (true, _) => (Some(line), layer.read()),
                    (false, Some(sounds)) => (None, sounds),
                    (false, None) => continue,
                };
                let (at, parts) = self.song.sounds_at(place);
                let ahead = (at - (self.song.pulse * parts).min(at)) as f64 / parts as f64;
                self.steps.push(Step {
                    layer: index,
                    call_pulse,
                    nanos: (f64::from(call_pulse) + ahead) * self.song.pulse_nanos(),
                    scan: layer.playing,
                    line,
                    world: layer.world,
                    known: layer.world_is_known(),
                    sounds,
                });
            }
            self.song.next_place += 1;
        }
    }

    /// Lands all that waits for `place` on one layer; a change that lands may make the next press
    /// due there too.
    fn land_at(&mut self, index: usize, place: u64) {
        let launch_at = self.launch_at;
        let layer = &mut self.layers[index];
        for _ in 0..8 {
            let change = layer.change_is_due(place, launch_at);
            let presses = layer.presses_due(place, launch_at);
            if !change && presses == [false; 3] {
                return;
            }
            if change {
                let step = layer.heard_len();
                layer.land_change(place, launch_at);
                self.lands_in_the_past |= layer.waits.sync
                    && launch_at == ChangeAt::Step
                    && layer.heard_len() < step
                    && self.song.is_swung();
            }
            layer.land_presses(place, presses);
        }
        panic!("the model lands without end on {place}: {layer:?}");
    }

    fn press_launch(&mut self, pressed: usize, action: LaunchAction, all: bool) {
        let (runs, place) = (self.song.runs(), self.song.next_place);
        let first = self.layers[pressed].clone();
        let takes_back = first.waits.holds(action);
        for index in (0..self.layers.len()).filter(|index| all || *index == pressed) {
            if !self.offers(Act::Launch(index, action, false)) {
                continue;
            }
            let layer = &mut self.layers[index];
            layer.waits.drop_action(action);
            if takes_back {
                continue;
            }
            match action {
                LaunchAction::Pause => {
                    layer.waits.pause = (layer.paused == first.paused).then_some(!first.paused);
                }
                LaunchAction::Freeze => {
                    layer.waits.freeze = (layer.frozen == first.frozen).then_some(!first.frozen);
                }
                LaunchAction::Launch => layer.waits.launch = true,
                LaunchAction::RestartScan => layer.waits.restart_scan = true,
                LaunchAction::Sync if !runs || layer.is_in_time(place) => layer.start = 0,
                LaunchAction::Sync => layer.waits.sync = true,
            }
            if !runs {
                layer.land_presses(place, [true; 3]);
            }
        }
    }

    fn press_dir(&mut self, pressed: usize, dir: ScanDirection, all: bool) {
        let (runs, place, launch_at) = (self.song.runs(), self.song.next_place, self.launch_at);
        let first = &self.layers[pressed];
        let (playing, set) = (first.playing.dir, first.as_set().dir);
        let takes_back = set != playing && [set, playing].contains(&dir);
        for index in (0..self.layers.len()).filter(|index| all || *index == pressed) {
            if !self.offers(Act::DirTile(index, dir, false)) {
                continue;
            }
            let layer = &mut self.layers[index];
            let to = if takes_back { layer.playing.dir } else { dir };
            layer.edit_scan(Edit::Dir(to), true, launch_at, runs, place);
        }
    }

    fn press_rate(&mut self, index: usize, length: u64, shift: bool) {
        let (runs, place, launch_at) = (self.song.runs(), self.song.next_place, self.launch_at);
        let layer = &mut self.layers[index];
        let (playing, set) = match shift {
            true => (layer.playing.unit, layer.as_set().unit),
            false => (layer.rate, layer.rate_as_set()),
        };
        if length == playing && set == playing {
            let takes_back = std::mem::take(&mut layer.waits.rate_sync);
            if takes_back {
                return;
            }
            if !runs || layer.is_in_time(place) {
                layer.start = 0;
            } else {
                layer.waits.rate_sync = true;
            }
            return;
        }
        layer.waits.rate_sync = false;
        let to = if set != playing && set == length {
            playing
        } else {
            length
        };
        match shift {
            true => layer.edit_scan(Edit::Unit(to), false, launch_at, runs, place),
            false => layer.set_rate(to, runs, place),
        }
    }
}
