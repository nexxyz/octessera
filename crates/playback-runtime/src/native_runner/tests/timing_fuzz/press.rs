//! The presses of the Launch and Rate pages, and what the Launch page shows of them.

use super::act::Act;
use super::layer::{Does, Layer, Press, BEHAVIOR, LINE};
use super::model::Model;
use super::song::State;
use super::*;
use crate::native_runner::launch::LaunchAction::{
    PauseBehavior, PauseLayer, PauseScan, RestartBehavior, RestartLayer, RestartScan, SyncBehavior,
    SyncLayer, SyncScan,
};
use crate::native_runner::led_color::LedColor;

/// What a tile of the Launch page shows: a color, and whether it blinks.
pub(super) type Tile = (LedColor, bool);

fn parts(action: LaunchAction) -> &'static [usize] {
    match action {
        PauseLayer | RestartLayer | SyncLayer => &[BEHAVIOR, LINE],
        PauseBehavior | RestartBehavior | SyncBehavior => &[BEHAVIOR],
        PauseScan | RestartScan | SyncScan => &[LINE],
    }
}

fn does(action: LaunchAction) -> Does {
    match action {
        PauseLayer | PauseBehavior | PauseScan => Does::Pause,
        RestartLayer | RestartBehavior | RestartScan => Does::Restart,
        SyncLayer | SyncBehavior | SyncScan => Does::Sync,
    }
}

fn is_pause(does: Does) -> bool {
    matches!(does, Does::Pause | Does::GoOn)
}

impl Layer {
    /// Whether `action`'s tile is lit: an action for the whole layer on any that is not empty.
    fn takes(&self, action: LaunchAction) -> bool {
        match parts(action) {
            [part] => self.has(*part),
            _ => !self.is_empty(),
        }
    }

    /// The parts `action` acts on: on a layer with only one, every action is for the whole layer.
    fn parts(&self, action: LaunchAction) -> &'static [usize] {
        match self.has(BEHAVIOR) && self.has(LINE) {
            true => parts(action),
            false => &[BEHAVIOR, LINE],
        }
    }

    /// Those of them the layer has, which its tile shows. Known: on Keys with a scan the runner lets a
    /// waiting Step Rate hide the press for the layer beside it from the tiles of the whole layer.
    fn shown_parts(&self, action: LaunchAction) -> impl Iterator<Item = &'static usize> + '_ {
        let all = allows_known() || !self.has(BEHAVIOR) && !self.has(LINE);
        let parts = if allows_known() {
            parts(action)
        } else {
            self.parts(action)
        };
        parts.iter().filter(move |part| all || self.has(**part))
    }

    fn waits_with(&self, part: usize) -> Option<Does> {
        self.waits[part].map(|press| press.does)
    }

    fn is_paused(&self, action: LaunchAction) -> bool {
        self.shown_parts(action)
            .all(|part| self.parts[*part].is_paused())
    }

    fn will_be_paused(&self, action: LaunchAction) -> bool {
        self.shown_parts(action)
            .all(|part| match self.waits_with(*part) {
                Some(Does::Pause) => true,
                Some(Does::GoOn) => false,
                _ => self.parts[*part].is_paused(),
            })
    }

    /// Whether `action`'s tile blinks, so that a press takes back what waits.
    fn blinks(&self, action: LaunchAction) -> bool {
        match does(action) {
            Does::Pause => self.is_paused(action) != self.will_be_paused(action),
            does => self
                .shown_parts(action)
                .all(|part| self.waits_with(*part) == Some(does)),
        }
    }

    fn waiting_dir(&self) -> Option<ScanDirection> {
        match self.waits_with(LINE) {
            Some(Does::Turn(dir)) => Some(dir),
            _ => None,
        }
    }
}

impl Model {
    /// The press does `does` to one part at Launch At, or at once while nothing waits. A pause or going
    /// on that the part has already only drops what would undo it.
    fn press(&mut self, index: usize, part: usize, does: Does) {
        let (waits, place, at) = (
            self.song.presses_wait(),
            self.song.next_place,
            self.launch_at,
        );
        let now = place;
        let layer = &mut self.layers[index];
        let paused = layer.parts[part].is_paused();
        let waiting = &mut layer.waits[part];
        if does == Does::Pause && paused {
            waiting.take_if(|press| !matches!(press.does, Does::Rate(_) | Does::Turn(_)));
        } else if does == Does::GoOn && !paused {
            waiting.take_if(|press| press.does == Does::Pause);
        } else if waits {
            let place = layer.moment(part, at, place);
            layer.waits[part] = Some(Press { does, at, place });
        } else {
            *waiting = None;
            // Once Play goes on, what starts over does so on its next step in the song.
            let on_the_beat = does == Does::Restart && self.song.state == State::Paused;
            let len = if on_the_beat { layer.len(part) } else { 1 };
            layer.does(part, does, place.next_multiple_of(len));
        }
        layer.keep_the_missing_part_along(now);
    }

    fn take_back(&mut self, index: usize, part: usize, does: Does) {
        self.layers[index].waits[part]
            .take_if(|press| press.does == does || is_pause(press.does) && is_pause(does));
        self.layers[index].keep_the_missing_part_along(self.song.next_place);
    }

    pub(super) fn press_launch(&mut self, pressed: usize, action: LaunchAction, all: bool) {
        let first = &self.layers[pressed];
        if !first.takes(action) {
            return;
        }
        let takes_back = first.blinks(action);
        let to = match does(action) {
            Does::Pause if first.is_paused(action) => Does::GoOn,
            does => does,
        };
        for index in (0..LAYER_COUNT).filter(|index| all || *index == pressed) {
            if !self.layers[index].takes(action) {
                continue;
            }
            for part in self.layers[index].parts(action) {
                match takes_back {
                    true => self.take_back(index, *part, to),
                    false => self.press(index, *part, to),
                }
            }
        }
    }

    pub(super) fn press_dir(&mut self, pressed: usize, back: bool, all: bool) {
        use ScanDirection::{Forward, PingPong, Reverse};
        let place = self.song.next_place;
        let first = &self.layers[pressed];
        if !first.has(LINE) {
            return;
        }
        let playing = first.scan.dir;
        let to = match (first.waiting_dir().unwrap_or(first.scan.dir), back) {
            (Forward, false) | (PingPong, true) => Reverse,
            (Reverse, false) | (Forward, true) => PingPong,
            (PingPong, false) | (Reverse, true) => Forward,
        };
        for index in (0..LAYER_COUNT).filter(|index| all || *index == pressed) {
            let layer = &mut self.layers[index];
            if !layer.has(LINE) {
                continue;
            }
            if to != playing && layer.scan.dir != to {
                self.press(index, LINE, Does::Turn(to));
            } else if layer.waiting_dir().is_some() {
                layer.waits[LINE] = None;
                layer.keep_the_missing_part_along(place);
            }
        }
    }

    /// The lit tile syncs the part whose rate the view shows.
    pub(super) fn press_rate(&mut self, index: usize, length: u64, shift: bool) {
        let part = if shift { LINE } else { BEHAVIOR };
        let layer = &self.layers[index];
        if layer.is_empty() || shift && !layer.has(LINE) {
            return;
        }
        let rate = Does::Rate(length);
        if layer.waits_with(part) == Some(rate) {
            self.layers[index].waits[part] = None;
            self.layers[index].keep_the_missing_part_along(self.song.next_place);
        } else if layer.len(part) == length {
            let sync = if shift { SyncScan } else { SyncBehavior };
            self.press_launch(index, sync, false);
        } else {
            self.press(index, part, rate);
        }
    }

    /// Whether something the player set waits.
    pub(super) fn something_waits(&self) -> bool {
        let waits = |layer: &Layer| layer.waits != [None; 2] || layer.page.is_some();
        self.layers.iter().any(waits)
            || self.song.state == State::Playing && self.song.has_a_swing_to_come()
    }

    fn is_out_of_time(&self, layer: &Layer, action: LaunchAction) -> bool {
        self.song.runs()
            && layer.parts(action).iter().any(|part| {
                layer.has(*part)
                    && !layer.parts[*part].is_paused()
                    && !layer.is_in_time(*part, self.song.next_place)
            })
    }

    /// What column `x` of the Launch page shows for a layer, or in column 8 for the page.
    pub(super) fn tile(&self, x: usize, y: usize) -> Tile {
        let dark = (LedColor::BLACK, false);
        let layer = &self.layers[y];
        let action = |x: usize| LaunchAction::ALL[x];
        match x {
            0..=5 if !layer.takes(action(x)) => dark,
            0..=2 => {
                let color = match layer.will_be_paused(action(x)) {
                    true => LedColor::RED,
                    false => LedColor::GREEN,
                };
                (color, layer.blinks(action(x)))
            }
            3..=5 if layer.blinks(action(x)) => (LedColor::WHITE, true),
            3..=5 if layer.blinks(action(x + 3)) => (LedColor::YELLOW, true),
            3..=5 if self.is_out_of_time(layer, action(x)) => (LedColor::YELLOW, false),
            3..=5 => (LedColor::WHITE.dim(3), false),
            6 if !layer.has(LINE) => dark,
            6 => {
                let waiting = layer.waiting_dir();
                let color = match waiting.unwrap_or(layer.scan.dir) {
                    ScanDirection::Forward => LedColor::BLUE,
                    ScanDirection::Reverse => LedColor::MAGENTA,
                    ScanDirection::PingPong => LedColor::WHITE,
                };
                (color, waiting.is_some())
            }
            _ => {
                let at = [LaunchAt::Step, LaunchAt::Beat, LaunchAt::Bar].get(y);
                let bright = at == Some(&self.launch_at);
                match at.is_some() || y == GRID_HEIGHT - 1 {
                    true if bright => (LedColor::GREEN, false),
                    true => (LedColor::GREEN.dim(5), false),
                    false => dark,
                }
            }
        }
    }

    /// Whether the layer of `act` has a menu row or tile for it that does something.
    pub(super) fn offers(&self, act: Act) -> bool {
        use super::act::Edit;
        use super::world::World;
        let full = |layer: usize| !self.layers[layer].is_empty();
        let scans = |layer: usize| self.layers[layer].has(LINE);
        match act {
            Act::Rate(layer, _) | Act::Restart(layer) => full(layer),
            Act::Scan(layer, Edit::On(_)) => full(layer),
            Act::Scan(layer, Edit::Repeat(_)) => {
                scans(layer) && self.layers[layer].scan.sections > 1
            }
            Act::Scan(layer, _) => scans(layer),
            Act::RateTile(_, length, _) => super::act::TILE_LENGTHS.contains(&length),
            Act::Pick(layer, behavior) => self.layers[layer].behavior != behavior,
            Act::Prepare(layer, on) => match self.layers[layer].world {
                World::Pages(pages) => pages.size != (1, 1) && pages.seen.is_some() != on,
                _ => false,
            },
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
            Act::Pulses(_) => self.song.external || self.song.state == State::Playing,
            _ => true,
        }
    }
}
