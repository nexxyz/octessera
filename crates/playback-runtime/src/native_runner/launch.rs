//! Launching: Pause, Restart and Sync, each for a whole layer, its behavior or its scan, from the
//! Launch page, an Aux click or a Faders tile alike, and the Scan Dir and rates the Launch and Rate
//! pages pick. While the transport plays a press waits for Launch At: the next beat or bar of the song,
//! or at `step` the next multiple of the part's own step size counted from the song's start; else it
//! acts at once. Each part, a layer's clock and what it moves, has one waiting press, and the newest
//! takes its place. `landing` lands them before a step on that pulse plays. What waits is live
//! state, never saved; Launch At is saved with the patch.

use super::algorithm::LayerClock;
use super::{NativeRunner, RuntimeTransportState, ScanDirection, GRID_HEIGHT};
use crate::timing_units::{note_unit_from_pulses, BAR_PULSES, BEAT_PULSES};

mod landing;

pub(crate) const LAUNCH_AT_KEY: &str = "play.launch.launchAt";
pub(crate) const DEFAULT_LAUNCH_AT: LaunchAt = LaunchAt::Bar;

platform_core::wire_name_enum! {
    /// When a press on the Launch and Rate pages or a picked page takes effect.
    #[derive(Clone, Copy, Debug, Eq, PartialEq)]
    pub(crate) enum LaunchAt {
        Step => "step",
        Beat => "beat",
        Bar => "bar",
    }
}

platform_core::wire_name_enum! {
    /// The Launch page's actions: its columns 1 to 6, then 4 to 6 with Shift.
    #[derive(Clone, Copy, Debug, Eq, PartialEq)]
    pub enum LaunchAction {
        PauseLayer => "pauseLayer",
        PauseBehavior => "pauseBehavior",
        PauseScan => "pauseScan",
        RestartLayer => "restartLayer",
        RestartBehavior => "restartBehavior",
        RestartScan => "restartScan",
        SyncLayer => "syncLayer",
        SyncBehavior => "syncBehavior",
        SyncScan => "syncScan",
    }
}

impl LaunchAction {
    /// What a press does to each part, but that Pause lets go on what is all paused.
    fn press(self) -> PartAction {
        match self {
            Self::PauseLayer | Self::PauseBehavior | Self::PauseScan => PartAction::Pause,
            Self::RestartLayer | Self::RestartBehavior | Self::RestartScan => PartAction::Restart,
            Self::SyncLayer | Self::SyncBehavior | Self::SyncScan => PartAction::Sync,
        }
    }

    pub(crate) const fn label(self) -> &'static str {
        match self {
            Self::PauseLayer => "Pause Layer",
            Self::PauseBehavior => "Pause Behavior",
            Self::PauseScan => "Pause Scan",
            Self::RestartLayer => "Restart Layer",
            Self::RestartBehavior => "Restart Behavior",
            Self::RestartScan => "Restart Scan",
            Self::SyncLayer => "Sync Layer",
            Self::SyncBehavior => "Sync Behavior",
            Self::SyncScan => "Sync Scan",
        }
    }

    /// The parts of a layer it acts on.
    pub(super) fn parts(self) -> &'static [LayerClock] {
        match self {
            Self::PauseLayer | Self::RestartLayer | Self::SyncLayer => &LayerClock::ALL,
            Self::PauseBehavior | Self::RestartBehavior | Self::SyncBehavior => {
                &[LayerClock::Behavior]
            }
            Self::PauseScan | Self::RestartScan | Self::SyncScan => &[LayerClock::Line],
        }
    }
}

/// What a press does to one part of a layer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum PartAction {
    Pause,
    GoOn,
    Restart,
    Sync,
    /// The Rate page's rate, in pulses.
    Rate(u32),
    /// The Scan Dir the line turns to where it is.
    Turn(ScanDirection),
}

/// A press that waits for swung pulse `pulse`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct WaitingPress {
    pub(super) action: PartAction,
    pub(super) pulse: u64,
}

/// The press each part of a layer waits with, in the order of `LayerClock::ALL`.
pub(super) type WaitingPresses = [Option<WaitingPress>; 2];

/// What landed last at one place, on which parts and layers, for its toast.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Landed {
    action: Option<PartAction>,
    parts: [bool; 2],
    layers: u8,
}

impl Landed {
    fn note(&mut self, action: PartAction, parts: &[LayerClock], index: usize) {
        if self.action != Some(action) {
            *self = Self {
                action: Some(action),
                ..Self::default()
            };
        }
        for clock in parts {
            self.parts[*clock as usize] = true;
        }
        self.layers |= 1 << index;
    }

    fn toast(&self) -> Option<String> {
        let who = match self.layers.count_ones() {
            1 => format!("L{}", self.layers.trailing_zeros() + 1),
            count => format!("{count} layers"),
        };
        let part = match self.parts {
            [true, true] => "",
            [true, false] => " behavior",
            _ => " scan",
        };
        Some(match self.action? {
            PartAction::Pause => format!("{who}{part} paused"),
            PartAction::GoOn => format!("{who}{part} playing"),
            PartAction::Restart => format!("{who}{part} restarted"),
            PartAction::Sync => format!("{who}{part} in time"),
            PartAction::Rate(pulses) => {
                let kind = if self.parts[0] { "rate" } else { "scan" };
                format!("{who} {kind} {}", note_unit_from_pulses(pulses))
            }
            PartAction::Turn(direction) => {
                format!("{who} scan {}", direction.wire_name().replace('_', "-"))
            }
        })
    }
}

impl NativeRunner {
    /// Whether layer `index` has part `clock`: a behavior, or a scan line. An empty layer has neither.
    pub(super) fn layer_has_part(&self, index: usize, clock: LayerClock) -> bool {
        !self.layer_is_empty(index) && (clock == LayerClock::Behavior || self.layer_scans(index))
    }

    /// Whether `action` does anything on layer `index`. One for the whole layer does on every layer
    /// that is not empty.
    pub(super) fn launch_applies(&self, action: LaunchAction, index: usize) -> bool {
        match action.parts() {
            [clock] => self.layer_has_part(index, *clock),
            _ => !self.layer_is_empty(index),
        }
    }

    /// What part `clock` of layer `index` waits with.
    pub(super) fn waiting_action(&self, index: usize, clock: LayerClock) -> Option<PartAction> {
        let waiting = self.play_live.waiting_presses[index][clock as usize];
        waiting.map(|press| press.action)
    }

    /// Whether all that `action` pauses on layer `index` is paused, now or once what waits landed.
    pub(super) fn launch_pauses(&self, action: LaunchAction, index: usize, landed: bool) -> bool {
        action.parts().iter().all(|clock| {
            match self.waiting_action(index, *clock).filter(|_| landed) {
                Some(PartAction::Pause) => true,
                Some(PartAction::GoOn) => false,
                _ => self.transport.layer_clocks[index].count(*clock).paused,
            }
        })
    }

    /// Whether a press of `action` waits on layer `index`: pressing it again takes that back.
    pub(super) fn launch_waits(&self, action: LaunchAction, index: usize) -> bool {
        if action.press() == PartAction::Pause {
            return self.launch_pauses(action, index, true)
                != self.launch_pauses(action, index, false);
        }
        action
            .parts()
            .iter()
            .all(|clock| self.waiting_action(index, *clock) == Some(action.press()))
    }

    /// Whether some part of what `action` acts on, on layer `index`, runs elsewhere than it would had
    /// it run as it does now since Play. Stopped none does: Play starts them all together.
    pub(super) fn launch_is_out_of_time(&self, action: LaunchAction, index: usize) -> bool {
        self.steps_are_running()
            && action.parts().iter().any(|clock| {
                self.layer_has_part(index, *clock)
                    && !self.transport.layer_clocks[index].count(*clock).paused
                    && !self.clock_stands_in_time(index, *clock)
            })
    }

    /// Whether Play's first step came: not while stopped, nor before an external Start's first clock.
    pub(super) fn steps_are_running(&self) -> bool {
        self.transport.transport != RuntimeTransportState::Stopped
            && !self.transport.awaiting_external_downbeat
    }

    /// Whether a press waits for Launch At now, and does not act at once.
    pub(super) fn presses_wait(&self) -> bool {
        self.transport.transport == RuntimeTransportState::Playing
            && !self.transport.awaiting_external_downbeat
    }

    /// The swung pulse a press of now on part `clock` of layer `index` lands on: the downbeat, as long
    /// as that is still to come.
    pub(super) fn launch_pulse(&self, index: usize, clock: LayerClock) -> u64 {
        let length = match self.launch_at {
            LaunchAt::Step => u64::from(self.step_pulses(index, clock)),
            LaunchAt::Beat => BEAT_PULSES,
            LaunchAt::Bar => BAR_PULSES,
        };
        self.transport.unplayed_pulse.next_multiple_of(length)
    }

    /// A press of `action` on layer `index`, or with `all` on every layer it applies to, which the
    /// pressed one decides for: it waits, or takes back the one that waits. Pause pauses what still
    /// runs, and lets it go on once all of it is paused. On a layer with one part every action is for
    /// the whole layer.
    pub(super) fn press_launch(
        &mut self,
        action: LaunchAction,
        index: usize,
        all: bool,
    ) -> Result<(), String> {
        if !self.launch_applies(action, index) {
            let why = if self.layer_is_empty(index) {
                "is empty"
            } else {
                "not scanning"
            };
            self.show_toast(format!("L{} {why}", index + 1));
            return Ok(());
        }
        let takes_back = self.launch_waits(action, index);
        let to = match action.press() {
            PartAction::Pause if self.launch_pauses(action, index, false) => PartAction::GoOn,
            press => press,
        };
        let mut landed = Landed::default();
        for layer in (0..GRID_HEIGHT).filter(|layer| *layer == index || all) {
            if !self.launch_applies(action, layer) {
                continue;
            }
            let parts = if self.layer_has_part(layer, LayerClock::Line) {
                action.parts()
            } else {
                &LayerClock::ALL
            };
            let at_once = !takes_back && !self.presses_wait();
            if at_once && to == PartAction::Restart && parts == LayerClock::ALL {
                self.drain_layer_for_pause(layer);
            }
            for clock in parts {
                if takes_back {
                    self.take_press_back(layer, *clock, to);
                } else {
                    self.press_part(layer, *clock, to, &mut landed)?;
                }
            }
            self.keep_missing_line_along(layer);
        }
        self.toast_press(index, all, takes_back, landed);
        Ok(())
    }

    /// Takes back what part `clock` of layer `index` waits with, if a press for `action` left it.
    pub(super) fn take_press_back(&mut self, index: usize, clock: LayerClock, action: PartAction) {
        let toggles = |action| matches!(action, PartAction::Pause | PartAction::GoOn);
        self.play_live.waiting_presses[index][clock as usize]
            .take_if(|press| press.action == action || toggles(press.action) && toggles(action));
    }

    /// Has part `clock` of layer `index` do `action` at Launch At, in place of what it waited with, or
    /// at once. One that is paused or runs as `action` wants only drops what would change that.
    pub(super) fn press_part(
        &mut self,
        index: usize,
        clock: LayerClock,
        action: PartAction,
        landed: &mut Landed,
    ) -> Result<(), String> {
        let paused = self.transport.layer_clocks[index].count(clock).paused;
        let pulse = self.launch_pulse(index, clock);
        let waits = self.presses_wait();
        let waiting = &mut self.play_live.waiting_presses[index][clock as usize];
        match (action, paused) {
            (PartAction::Pause, true) => {
                waiting.take_if(|press| {
                    !matches!(press.action, PartAction::Rate(_) | PartAction::Turn(_))
                });
            }
            (PartAction::GoOn, false) => {
                waiting.take_if(|press| press.action == PartAction::Pause);
            }
            _ if waits => *waiting = Some(WaitingPress { action, pulse }),
            _ => {
                *waiting = None;
                self.land_press(index, clock, action, landed)?;
            }
        }
        Ok(())
    }

    /// The scan line of a layer that does not scan is paused and waits as its behavior, so nothing is left
    /// that no tile shows, and a scan switched on later stays paused with its layer. A rate or Scan Dir is
    /// for its own part alone.
    pub(super) fn keep_missing_line_along(&mut self, index: usize) {
        if self.layer_has_part(index, LayerClock::Line) {
            return;
        }
        let [behavior, line] = [LayerClock::Behavior, LayerClock::Line];
        let paused = self.transport.layer_clocks[index].count(behavior).paused;
        self.set_clock_paused(index, line, paused);
        let waiting = &mut self.play_live.waiting_presses[index];
        waiting[line as usize] = waiting[behavior as usize]
            .filter(|press| !matches!(press.action, PartAction::Rate(_) | PartAction::Turn(_)));
    }

    /// Drops what layer `index` waits with on a part it no longer has.
    pub(super) fn drop_presses_without_a_part(&mut self, index: usize) {
        if self.layer_is_empty(index) {
            self.play_live.waiting_presses[index] = [None; 2];
        }
        self.keep_missing_line_along(index);
    }

    /// Says what a press on layer `index` or on `all` came to: taken back, landed at once, or waiting.
    pub(super) fn toast_press(
        &mut self,
        index: usize,
        all: bool,
        takes_back: bool,
        landed: Landed,
    ) {
        let (who, wait) = match all {
            true => ("All".into(), "wait"),
            false => (format!("L{}", index + 1), "waits"),
        };
        self.show_toast(match landed.toast() {
            _ if takes_back => format!("{who} canceled"),
            Some(landed) => landed,
            None => format!("{who} {wait} for {}", self.launch_at.wire_name()),
        });
    }

    /// Whether something the player pressed waits: on a part of a layer, a picked page, or a new
    /// swing, which comes at the next beat.
    pub(super) fn change_is_queued(&self) -> bool {
        self.waited_pulses().next().is_some()
            || self.transport.transport == RuntimeTransportState::Playing
                && self.swing() != self.transport.applied_swing
    }
}
