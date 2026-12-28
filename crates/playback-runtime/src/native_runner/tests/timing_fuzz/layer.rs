//! One layer of the model: what it plays, what the player set that still waits, and where its
//! scan line and world stand. A layer has two clocks, both counted from its start: the Step Rate
//! moves its behavior, scanning or not, and the Scan Unit moves the scan line, which reads the tiles
//! as they stand.

use super::act::{Edit, Scan};
use super::line::{pass_len, turned};
use super::song::{BAR, BEAT};
use super::world::World;
use super::*;

/// What a press of the Launch or Rate page left waiting.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Waits {
    pub(super) pause: Option<bool>,
    pub(super) freeze: Option<bool>,
    pub(super) launch: bool,
    pub(super) restart_scan: bool,
    pub(super) sync: bool,
    pub(super) rate_sync: bool,
}

impl Waits {
    pub(super) fn holds(&self, action: LaunchAction) -> bool {
        match action {
            LaunchAction::Pause => self.pause.is_some(),
            LaunchAction::Launch => self.launch,
            LaunchAction::Freeze => self.freeze.is_some(),
            LaunchAction::RestartScan => self.restart_scan,
            LaunchAction::Sync => self.sync,
        }
    }

    pub(super) fn drop_action(&mut self, action: LaunchAction) {
        match action {
            LaunchAction::Pause => self.pause = None,
            LaunchAction::Launch => self.launch = false,
            LaunchAction::Freeze => self.freeze = None,
            LaunchAction::RestartScan => self.restart_scan = false,
            LaunchAction::Sync => self.sync = false,
        }
    }
}

#[derive(Clone, Debug)]
pub(super) struct Layer {
    pub(super) behavior: &'static str,
    pub(super) world: World,
    pub(super) playing: Scan,
    pub(super) waiting: Option<Scan>,
    /// The waiting scan holds a direction from the Launch page, so it comes at Launch At.
    pub(super) at_launch: bool,
    pub(super) rate: u64,
    pub(super) waiting_rate: Option<u64>,
    /// Where the layer's beats and bars count from, the behavior's next step and the line's.
    pub(super) start: u64,
    pub(super) next_step: u64,
    pub(super) next_read: u64,
    /// The step of its pass the scan line plays next, counted on over the passes.
    pub(super) line: u64,
    pub(super) paused: bool,
    pub(super) frozen: bool,
    pub(super) waits: Waits,
    /// The docs leave open which section a line goes on in when Sections or Scan Axis change at
    /// `step`; the check takes the runner's once its place along the section is right.
    pub(super) open_section: bool,
    /// Known: after Restart Scan the runner counts on from a whole round of the count, not from its
    /// start, so a new Advance, page count or Interval then falls elsewhere than the docs say.
    pub(super) counted_over: bool,
    /// The runner's one clock has put the world elsewhere, by a step or change of the line; see
    /// `same_rates_only`.
    pub(super) world_apart: bool,
    /// It stands right again, but shows the page it had until its next step.
    pub(super) page_apart: bool,
}

impl Layer {
    pub(super) fn is_empty(&self) -> bool {
        self.behavior == "none"
    }

    pub(super) fn as_set(&self) -> Scan {
        self.waiting.unwrap_or(self.playing)
    }

    pub(super) fn rate_as_set(&self) -> u64 {
        self.waiting_rate.unwrap_or(self.rate)
    }

    /// The clock the player hears a layer step by: the line's, or without a scan the behavior's.
    pub(super) fn heard_len(&self) -> u64 {
        match self.playing.on {
            true => self.playing.unit,
            false => self.rate,
        }
    }

    pub(super) fn next_heard(&self) -> u64 {
        match self.playing.on {
            true => self.next_read,
            false => self.next_step,
        }
    }

    /// Whether the runner's one clock leaves the world where the docs say.
    pub(super) fn world_is_known(&self) -> bool {
        !same_rates_only()
            || !self.world_apart
                && !self.page_apart
                && (!self.playing.on || self.playing.unit == self.rate)
    }

    fn world_stands_right(&mut self) {
        let same = !self.playing.on || self.playing.unit == self.rate;
        self.page_apart |= std::mem::replace(&mut self.world_apart, !same);
    }

    /// Puts the behavior's next step on the first multiple of the Step Rate from `place` on, counted
    /// from the layer's start, and returns its number.
    fn count_steps(&mut self, place: u64) -> u64 {
        let number = (place - self.start).div_ceil(self.rate);
        self.next_step = self.start + number * self.rate;
        number
    }

    /// The same for the scan line and the Scan Unit.
    fn count_reads(&mut self, place: u64) -> u64 {
        let number = (place - self.start).div_ceil(self.playing.unit);
        self.next_read = self.start + number * self.playing.unit;
        number
    }

    /// The world goes to where it would be had the layer run as it is now since its start.
    fn world_goes_in_time(&mut self, place: u64) {
        let number = self.count_steps(place);
        self.world.stand(number);
        self.counted_over = false;
        self.world_stands_right();
    }

    fn line_goes_in_time(&mut self, place: u64) {
        self.line = self.count_reads(place);
    }

    fn go_in_time(&mut self, place: u64) {
        self.world_goes_in_time(place);
        self.line_goes_in_time(place);
    }

    /// Both clocks count from `place`, the line from its first step.
    fn count_from(&mut self, place: u64) {
        (self.start, self.next_step, self.next_read) = (place, place, place);
        self.line = 0;
        self.world_stands_right();
    }

    pub(super) fn start_at(&mut self, place: u64) {
        self.take_all_that_waits();
        self.count_from(place);
        self.world.start();
        self.counted_over = false;
    }

    pub(super) fn take_all_that_waits(&mut self) {
        self.playing = self.as_set();
        self.rate = self.rate_as_set();
        (self.waiting, self.waiting_rate, self.at_launch) = (None, None, false);
    }

    /// Whether both clocks are where they would be had the layer run as it is now since Play.
    pub(super) fn is_in_time(&self, place: u64) -> bool {
        let unit = self.playing.unit;
        let pass = pass_len(&self.playing);
        let line = !self.playing.on
            || self.start.is_multiple_of(unit) && self.line % pass == place.div_ceil(unit) % pass;
        line && self.start.is_multiple_of(self.rate)
            && self.world.stands_at(place.div_ceil(self.rate))
    }

    pub(super) fn set_rate(&mut self, rate: u64, runs: bool, place: u64) {
        if self.rate_as_set() == rate {
            return;
        }
        if runs && self.as_set().at != ChangeAt::Step && rate != self.rate {
            self.waiting_rate = Some(rate);
        } else {
            (self.rate, self.waiting_rate) = (rate, None);
            self.count_steps(place);
        }
    }

    pub(super) fn edit_scan(
        &mut self,
        edit: Edit,
        from_page: bool,
        launch_at: ChangeAt,
        runs: bool,
        place: u64,
    ) {
        let before = self.as_set();
        let mut set = before;
        edit.put_in(&mut set);
        if set == before {
            return;
        }
        let from_page = from_page || self.at_launch && !matches!(edit, Edit::Dir(_));
        let at_launch = from_page && set.dir != self.playing.dir;
        let at_same = Scan {
            at: self.playing.at,
            ..set
        };
        let heard = (set.on || self.playing.on) && at_same != self.playing;
        let waits = runs
            && if at_launch {
                launch_at != ChangeAt::Step
            } else {
                set.at != ChangeAt::Step && (self.playing.at == ChangeAt::Step || heard)
            };
        if waits {
            (self.waiting, self.at_launch) = (Some(set), at_launch);
            return;
        }
        self.waiting = Some(set);
        self.change_on_the_spot(place);
        if !runs {
            self.take_all_that_waits();
        }
    }

    /// What waits as a scan plays from the next step on: a direction turns the line where it is,
    /// scanning switched on starts it, and what the world counts goes on.
    pub(super) fn change_on_the_spot(&mut self, place: u64) {
        let was = self.playing;
        self.playing = self.as_set();
        (self.waiting, self.at_launch) = (None, false);
        // At `step` no Step Rate goes on waiting either.
        if self.playing.at == ChangeAt::Step && self.waiting_rate.is_some() {
            self.rate = self.rate_as_set();
            self.waiting_rate = None;
            self.count_steps(place);
        }
        let number = self.count_reads(place);
        if !self.playing.on {
            return;
        }
        if !was.on {
            self.line = match self.playing.at {
                ChangeAt::Step => 0,
                _ => number,
            };
            return;
        }
        if was.dir != self.playing.dir {
            self.line = turned(&was, self.line, self.playing.dir);
        }
        self.open_section |=
            was.sections != self.playing.sections || was.columns != self.playing.columns;
    }

    pub(super) fn change_is_due(&self, place: u64, launch_at: ChangeAt) -> bool {
        let at = match self.at_launch {
            true => launch_at,
            false => self.as_set().at,
        };
        (self.waiting.is_some() || self.waiting_rate.is_some())
            && match at {
                ChangeAt::Step => place == self.next_heard(),
                ChangeAt::Beat => (place - self.start).is_multiple_of(BEAT),
                ChangeAt::Bar => (place - self.start).is_multiple_of(BAR),
            }
    }

    /// A new Step Rate puts the world in time and leaves the line, another change the line and leaves
    /// the world; leaving `step` puts both in time.
    pub(super) fn land_change(&mut self, place: u64, launch_at: ChangeAt) {
        if self.at_launch && launch_at == ChangeAt::Step {
            self.change_on_the_spot(place);
            return;
        }
        let (scan, rate) = (self.playing, self.rate);
        self.take_all_that_waits();
        let left_step = scan.at == ChangeAt::Step && self.playing.at != ChangeAt::Step;
        let mut in_time = self.world;
        in_time.stand((place - self.start).div_ceil(self.rate));
        if left_step || rate != self.rate {
            self.world_goes_in_time(place);
        }
        // The runner's one clock stands the world in time with every change of the line, and with no
        // other while the layer scans.
        self.page_apart |= self.world_apart;
        self.world_apart = scan.on && scan == self.playing || self.world != in_time;
        if left_step || scan != self.playing {
            self.line_goes_in_time(place);
        }
    }

    /// Which waiting presses come at `place`: those that start or stop the layer, Sync Layer and
    /// the Rate page's.
    pub(super) fn presses_due(&self, place: u64, launch_at: ChangeAt) -> [bool; 3] {
        let song = |at: ChangeAt, step: bool| match at {
            ChangeAt::Step => step,
            ChangeAt::Beat => place.is_multiple_of(BEAT),
            ChangeAt::Bar => place.is_multiple_of(BAR),
        };
        let own_step = place == self.next_heard();
        let waits = &self.waits;
        let starts =
            waits.pause.is_some() || waits.freeze.is_some() || waits.launch || waits.restart_scan;
        [
            starts && song(launch_at, own_step),
            waits.sync && song(launch_at, place.is_multiple_of(self.heard_len())),
            waits.rate_sync && song(self.as_set().at, own_step),
        ]
    }

    /// Pause and freeze, then a launch or a restart of the scan, then the syncs.
    pub(super) fn land_presses(&mut self, place: u64, [starts, sync, rate_sync]: [bool; 3]) {
        let waits = self.waits;
        if starts {
            self.waits = Waits {
                sync: waits.sync,
                rate_sync: waits.rate_sync,
                ..Waits::default()
            };
        }
        self.waits.sync &= !sync;
        self.waits.rate_sync &= !rate_sync;
        if self.is_empty() {
            return;
        }
        if starts {
            self.paused = waits.pause.unwrap_or(self.paused);
            self.frozen = waits.freeze.unwrap_or(self.frozen);
            if waits.launch {
                self.start_at(place);
            } else if waits.restart_scan && self.as_set().on {
                self.take_all_that_waits();
                self.count_from(place);
                self.world.stand(0);
                self.counted_over = true;
            }
        }
        if sync && waits.sync || rate_sync && waits.rate_sync {
            self.start = 0;
            self.go_in_time(place);
        }
    }

    pub(super) fn restart(&mut self, runs: bool, place: u64) {
        if runs && self.playing.at != ChangeAt::Step {
            self.go_in_time(place);
        } else {
            self.line = 0;
            self.world.start();
            self.counted_over = false;
            self.world_stands_right();
        }
    }

    pub(super) fn pick(&mut self, behavior: &'static str, world: World, runs: bool, place: u64) {
        self.take_all_that_waits();
        self.behavior = behavior;
        self.world = world;
        self.playing.on = ["sequencer", "euclid"].contains(&behavior);
        self.playing.columns |= self.playing.on;
        self.playing.dir = ScanDirection::Forward;
        self.count_steps(place);
        self.count_reads(place);
        if runs && self.playing.at != ChangeAt::Step {
            self.go_in_time(place);
        } else {
            self.line = 0;
            self.world.stand(0);
            self.counted_over = false;
            self.world_stands_right();
        }
    }

    /// The behavior's step due now, whatever the line does; whether it plays. A paused or frozen
    /// one counts on.
    pub(super) fn step(&mut self) -> bool {
        self.next_step += self.rate;
        self.world_apart |= self.playing.on && self.playing.unit != self.rate;
        if self.paused || self.frozen {
            self.world.pass();
        } else {
            self.world.step();
            self.page_apart = false;
        }
        !self.paused
    }

    /// The line's step due now; whether it plays. At `step` a paused line stays where it stopped.
    pub(super) fn read(&mut self) -> bool {
        self.next_read += self.playing.unit;
        let holds = self.paused && self.playing.at == ChangeAt::Step;
        self.line += u64::from(!holds);
        // The runner's world steps with the line, or holds with it.
        self.world_apart |= holds || self.playing.unit != self.rate;
        !self.paused
    }
}
