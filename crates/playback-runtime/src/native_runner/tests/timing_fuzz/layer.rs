//! One layer of the model: its behavior and its scan line, each a part with steps, a start and a
//! pause of its own, and what the player pressed that still waits.

use super::act::{Edit, Scan};
use super::line::{place as line_place, turned, Place};
use super::part::Part;
use super::song::{BAR, BEAT};
use super::world::{Page, World};
use super::*;

/// What a press does to one part.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Does {
    Pause,
    GoOn,
    Restart,
    Sync,
    Rate(u64),
    Turn(ScanDirection),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Press {
    pub(super) does: Does,
    /// The warped pulse the Launch At it was made with makes.
    pub(super) place: u64,
}

pub(super) const BEHAVIOR: usize = 0;
pub(super) const LINE: usize = 1;

#[derive(Clone, Debug)]
pub(super) struct Layer {
    pub(super) behavior: &'static str,
    pub(super) world: World,
    /// How often the behavior stepped or started over: its count alone can come back to where it was.
    pub(super) changes: u64,
    pub(super) scan: Scan,
    pub(super) rate: u64,
    pub(super) parts: [Part; 2],
    /// The line was turned round since its last step, so its next one reads the same tiles again.
    turned: bool,
    /// The layer's notes ended since the line read last, so its next step compares with dark tiles.
    pub(super) fresh: bool,
    pub(super) waits: [Option<Press>; 2],
    /// A page picked by hand and when it comes.
    pub(super) page: Option<(Page, u64)>,
}

impl Layer {
    pub(super) fn new(behavior: &'static str, world: World, scan: Scan, rate: u64) -> Self {
        Self {
            behavior,
            world,
            changes: 0,
            scan,
            rate,
            parts: [Part::default(); 2],
            turned: false,
            fresh: true,
            waits: [None; 2],
            page: None,
        }
    }

    pub(super) fn is_empty(&self) -> bool {
        self.behavior == "none"
    }

    /// A layer that does not scan has no line, and an empty one has neither part.
    pub(super) fn has(&self, part: usize) -> bool {
        !self.is_empty() && (part == BEHAVIOR || self.scan.on)
    }

    pub(super) fn len(&self, part: usize) -> u64 {
        [self.rate, self.scan.unit][part]
    }

    pub(super) fn left(&self, part: usize, place: u64) -> i64 {
        self.parts[part].left(self.len(part), place)
    }

    /// The song's next bar or beat, or the next multiple of the part's own step.
    pub(super) fn moment(&self, part: usize, at: LaunchAt, place: u64) -> u64 {
        let len = match at {
            LaunchAt::Bar => BAR,
            LaunchAt::Beat => BEAT,
            LaunchAt::Step => self.len(part),
        };
        place.next_multiple_of(len)
    }

    /// The part goes where it would be had it always run as it does now from its own start.
    fn go_in_time(&mut self, part: usize, place: u64) {
        let own = &mut self.parts[part];
        let before = own.number;
        own.count([self.rate, self.scan.unit][part], place);
        match part {
            BEHAVIOR => {
                self.world.stand(own.number);
                if !own.is_paused() {
                    self.world.run();
                }
            }
            _ => self.turned &= own.number == before,
        }
    }

    /// Where the line read last, and which way it was going.
    fn came(&self) -> Option<Place> {
        let number = self.parts[LINE].number;
        if self.turned {
            let (section, along, back) = line_place(&self.scan, number);
            return Some((section, along, !back));
        }
        let last = number.checked_sub(1)?;
        Some(line_place(&self.scan, last))
    }

    pub(super) fn set_rate(&mut self, rate: u64, place: u64) {
        if self.rate != rate {
            self.rate = rate;
            self.go_in_time(BEHAVIOR, place);
        }
    }

    pub(super) fn edit_scan(&mut self, edit: Edit, place: u64) {
        let before = self.scan;
        edit.put_in(&mut self.scan);
        // Another Scan Unit or Scan Dir moves only the line; any other edit ends the layer's notes.
        let same = |one: Scan| (one.on, one.columns, one.sections, one.repeat);
        self.fresh |= same(self.scan) != same(before);
        if self.scan != before {
            self.go_in_time(LINE, place);
            self.drop_presses_on_nothing(place);
        }
    }

    /// Restart Layer in Build: a fresh world, in time, or while stopped both parts at the top.
    pub(super) fn restart(&mut self, runs: bool, place: u64) {
        if runs {
            self.fresh |= !self.scan.on;
            self.go_in_time(BEHAVIOR, place);
            self.go_in_time(LINE, place);
        } else {
            self.rewind();
        }
    }

    pub(super) fn pick(&mut self, behavior: &'static str, world: World, place: u64) {
        self.behavior = behavior;
        self.world = world;
        self.page = None;
        self.scan.on = ["sequencer", "euclid"].contains(&behavior);
        self.scan.columns |= self.scan.on;
        self.scan.dir = ScanDirection::Forward;
        (self.turned, self.fresh) = (false, true);
        self.go_in_time(BEHAVIOR, place);
        self.go_in_time(LINE, place);
        self.drop_presses_on_nothing(place);
    }

    /// The part whose steps play the layer's notes.
    pub(super) fn plays(&self) -> usize {
        if self.scan.on {
            LINE
        } else {
            BEHAVIOR
        }
    }

    /// An empty layer waits with nothing.
    fn drop_presses_on_nothing(&mut self, place: u64) {
        if self.is_empty() {
            self.waits = [None; 2];
        }
        self.keep_the_missing_line_along(place);
    }

    /// The line of a layer that does not scan pauses and waits as its behavior; a rate or a Scan Dir is
    /// for its own part alone.
    pub(super) fn keep_the_missing_line_along(&mut self, place: u64) {
        if self.has(LINE) {
            return;
        }
        match self.parts[BEHAVIOR].is_paused() {
            true => self.parts[LINE].pause(place),
            false => self.go_on(LINE, place),
        }
        self.waits[LINE] = self.waits[BEHAVIOR]
            .filter(|press| !matches!(press.does, Does::Rate(_) | Does::Turn(_)));
    }

    fn go_on(&mut self, part: usize, place: u64) {
        self.parts[part].go_on(place);
        if part == BEHAVIOR {
            self.world.run();
        }
    }

    pub(super) fn does(&mut self, part: usize, does: Does, place: u64) {
        if self.is_empty() {
            return;
        }
        let len = self.len(part);
        let plays = part == self.plays();
        let own = &mut self.parts[part];
        match does {
            Does::Pause => {
                self.fresh |= plays && !own.is_paused();
                own.pause(place);
            }
            Does::GoOn => self.go_on(part, place),
            Does::Restart => {
                own.start_over(place);
                match part {
                    BEHAVIOR => {
                        // Under a scan line, which plays on, the notes go on too.
                        self.fresh |= plays;
                        self.world.start();
                        self.changes += 1;
                    }
                    _ => self.turned = false,
                }
            }
            Does::Sync => {
                own.go_with_the_song();
                self.go_in_time(part, place);
            }
            Does::Rate(rate) if part == BEHAVIOR => self.set_rate(rate, place),
            Does::Rate(unit) => {
                self.scan.unit = unit;
                self.go_in_time(LINE, place);
            }
            Does::Turn(to) => {
                let came = self.came();
                let next = self.parts[LINE].number;
                let number = turned(&self.scan, next, came, to);
                self.scan.dir = to;
                self.parts[LINE].go_to(number, len);
                self.turned = came.is_some_and(|(_, _, back)| match to {
                    ScanDirection::Forward => back,
                    ScanDirection::Reverse => !back,
                    ScanDirection::PingPong => false,
                });
            }
        }
    }

    pub(super) fn turn_to(&mut self, page: Page) {
        self.page = None;
        if let World::Pages(pages) = &mut self.world {
            pages.pick(page);
        }
    }

    /// A smaller canvas moves a waiting page to the nearest one left, and drops it where that one plays;
    /// with `Advance` on, one it leaves alone may still differ when it comes.
    pub(super) fn fit_the_waiting_page(&mut self) {
        let (World::Pages(pages), Some((page, at))) = (self.world, self.page) else {
            return;
        };
        let fitted = pages.fit(page);
        let stays = fitted != pages.shown() || pages.advance > 0 && fitted == page;
        self.page = stays.then_some((fitted, at));
    }

    /// Whether both parts start over with the presses that land, which ends the layer's notes.
    fn starts_over(&self, lands: impl Fn(&Press) -> bool) -> bool {
        let restarts = |press: &Press| press.does == Does::Restart && lands(press);
        self.waits
            .iter()
            .all(|press| press.as_ref().is_some_and(restarts))
    }

    /// Lands what waits for `place`: the behavior's press, the line's, then a picked page.
    pub(super) fn land(&mut self, place: u64) {
        self.fresh |= self.starts_over(|press| press.place == place);
        for part in [BEHAVIOR, LINE] {
            if let Some(press) = self.waits[part].take_if(|press| press.place == place) {
                self.does(part, press.does, place);
            }
        }
        self.keep_the_missing_line_along(place);
        if let Some((page, _)) = self.page.filter(|(_, at)| *at == place) {
            self.turn_to(page);
        }
    }

    /// A new start of the song is a bar: all that waits lands.
    pub(super) fn land_all(&mut self, place: u64) {
        self.fresh |= self.starts_over(|_| true);
        for part in [BEHAVIOR, LINE] {
            if let Some(press) = self.waits[part].take() {
                self.does(part, press.does, place);
            }
        }
        self.keep_the_missing_line_along(place);
        if let Some((page, _)) = self.page {
            self.turn_to(page);
        }
    }

    /// Stop drops the presses, but a rate, a Scan Dir or a page comes in.
    pub(super) fn settle(&mut self, place: u64) {
        for press in self.waits.iter_mut() {
            press.take_if(|press| !matches!(press.does, Does::Rate(_) | Does::Turn(_)));
        }
        self.land_all(place);
    }

    pub(super) fn rewind(&mut self) {
        self.parts.iter_mut().for_each(Part::rewind);
        (self.turned, self.fresh) = (false, true);
        self.world.start();
    }

    pub(super) fn step(&mut self) {
        self.parts[BEHAVIOR].step();
        self.world.step();
        self.changes += 1;
    }

    /// The step of the line due now, whose tiles it reads.
    pub(super) fn read(&mut self) -> u64 {
        let number = self.parts[LINE].number;
        self.turned = false;
        self.parts[LINE].step();
        number
    }

    /// Fn + Main: one step of each part that is not paused, unless the one that plays is.
    pub(super) fn step_by_hand(&mut self) {
        if self.parts[self.plays()].is_paused() {
            return;
        }
        if !self.parts[BEHAVIOR].is_paused() {
            self.parts[BEHAVIOR].step_by_hand(self.rate);
            self.world.step();
        }
        if self.has(LINE) && !self.parts[LINE].is_paused() {
            self.turned = false;
            self.parts[LINE].step_by_hand(self.scan.unit);
        }
    }

    /// Whether the part takes its next step where and when it would had it run as it does now since
    /// Play.
    pub(super) fn is_in_time(&self, part: usize, place: u64) -> bool {
        let len = self.len(part);
        let next = place + self.left(part, place) as u64;
        let step = next / len;
        next.is_multiple_of(len)
            && match part {
                BEHAVIOR => self.world.stands_at(step),
                _ => {
                    line_place(&self.scan, self.parts[LINE].number) == line_place(&self.scan, step)
                }
            }
    }
}
