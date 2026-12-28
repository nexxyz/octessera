//! One layer of the model: what it plays, what the player set that still waits, and where its
//! steps, scan line and world stand. A step comes at the layer's start plus whole step lengths.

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
    /// Where the layer's beats and bars count from, and its next step.
    pub(super) start: u64,
    pub(super) next: u64,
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

    pub(super) fn step_len(&self) -> u64 {
        match self.playing.on {
            true => self.playing.unit,
            false => self.rate,
        }
    }

    /// Whether the layer stands still for good while paused, which only a scan at `step` does.
    fn holds_while_paused(&self) -> bool {
        self.playing.on && self.playing.at == ChangeAt::Step
    }

    /// Puts the next step on the first multiple of the step length from `place` on, counted from
    /// the layer's start, and returns its number.
    fn next_step_from(&mut self, place: u64) -> u64 {
        let number = (place - self.start).div_ceil(self.step_len());
        self.next = self.start + number * self.step_len();
        number
    }

    /// Goes to where the layer would be had it run as it is now since its start.
    fn go_in_time(&mut self, place: u64) {
        let number = self.next_step_from(place);
        self.line = number;
        self.world.stand(number);
        self.counted_over = false;
    }

    pub(super) fn start_at(&mut self, place: u64) {
        self.take_all_that_waits();
        (self.start, self.next, self.line) = (place, place, 0);
        self.world.start();
        self.counted_over = false;
    }

    pub(super) fn take_all_that_waits(&mut self) {
        self.playing = self.as_set();
        self.rate = self.rate_as_set();
        (self.waiting, self.waiting_rate, self.at_launch) = (None, None, false);
    }

    /// Whether the layer is where it would be had it run as it is now since Play.
    pub(super) fn is_in_time(&self, place: u64) -> bool {
        let song_step = place.div_ceil(self.step_len());
        let pass = pass_len(&self.playing);
        self.start.is_multiple_of(self.step_len())
            && (!self.playing.on || self.line % pass == song_step % pass)
            && self.world.stands_at(song_step)
    }

    pub(super) fn set_rate(&mut self, rate: u64, runs: bool, place: u64) {
        if self.rate_as_set() == rate {
            return;
        }
        let waits =
            runs && !self.playing.on && self.as_set().at != ChangeAt::Step && rate != self.rate;
        if waits {
            self.waiting_rate = Some(rate);
        } else {
            (self.rate, self.waiting_rate) = (rate, None);
            self.next_step_from(place);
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
        if runs && set.at == ChangeAt::Step {
            if let Some(rate) = self.waiting_rate.take() {
                self.rate = rate;
                self.next_step_from(place);
            }
        } else if !runs {
            self.take_all_that_waits();
        }
    }

    /// What waits as a scan plays from the next step on: a direction turns the line where it is,
    /// scanning switched on starts it, and what the world counts goes on.
    pub(super) fn change_on_the_spot(&mut self, place: u64) {
        let was = self.playing;
        self.playing = self.as_set();
        (self.waiting, self.at_launch) = (None, false);
        let number = self.next_step_from(place);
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
                ChangeAt::Step => place == self.next,
                ChangeAt::Beat => (place - self.start).is_multiple_of(BEAT),
                ChangeAt::Bar => (place - self.start).is_multiple_of(BAR),
            }
    }

    pub(super) fn land_change(&mut self, place: u64, launch_at: ChangeAt) {
        if self.at_launch && launch_at == ChangeAt::Step {
            self.change_on_the_spot(place);
        } else {
            self.take_all_that_waits();
            self.go_in_time(place);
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
        let own_step = place == self.next;
        let waits = &self.waits;
        let starts =
            waits.pause.is_some() || waits.freeze.is_some() || waits.launch || waits.restart_scan;
        [
            starts && song(launch_at, own_step),
            waits.sync && song(launch_at, place.is_multiple_of(self.step_len())),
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
                (self.start, self.next, self.line) = (place, place, 0);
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
        }
    }

    pub(super) fn pick(&mut self, behavior: &'static str, world: World, runs: bool, place: u64) {
        self.take_all_that_waits();
        self.behavior = behavior;
        self.world = world;
        self.playing.on = ["sequencer", "euclid"].contains(&behavior);
        self.playing.columns |= self.playing.on;
        self.playing.dir = ScanDirection::Forward;
        self.next_step_from(place);
        if runs && self.playing.at != ChangeAt::Step {
            self.go_in_time(place);
        } else {
            self.line = 0;
            self.world.stand(0);
            self.counted_over = false;
        }
    }

    /// Counts the step due now; whether it plays.
    pub(super) fn step(&mut self) -> bool {
        self.next += self.step_len();
        if self.paused && self.holds_while_paused() {
            return false;
        }
        self.line += 1;
        if self.paused || self.frozen {
            self.world.pass();
        } else {
            self.world.step();
        }
        !self.paused
    }
}
