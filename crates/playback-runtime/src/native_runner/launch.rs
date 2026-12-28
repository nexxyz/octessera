//! The Launch page's five actions, each on one layer: Pause Layer, Launch Layer, Freeze Grid,
//! Restart Scan and Sync Layer, from the page, an Aux click or a Faders tile alike. While the
//! transport runs a press waits for Launch At: the layer's next step, or the song's next beat or
//! bar; `change_at` finds that place and lands here before a step on it plays. A second press takes
//! a waiting one back. Stopped, or before an external Start's first clock, an action acts at once.
//! Pause, Freeze and what waits are live state, never saved; Launch At is saved with the patch.

use super::{ChangeAt, NativeRunner, ScanMode, GRID_HEIGHT};

pub(crate) const LAUNCH_AT_KEY: &str = "play.launch.launchAt";
pub(crate) const DEFAULT_LAUNCH_AT: ChangeAt = ChangeAt::Bar;

platform_core::wire_name_enum! {
    /// An action of the Launch page, in the order of its columns.
    #[derive(Clone, Copy, Debug, Eq, PartialEq)]
    pub enum LaunchAction {
        Pause => "pause",
        Launch => "launch",
        Freeze => "freeze",
        RestartScan => "restartScan",
        Sync => "sync",
    }
}

/// What the Launch and Rate pages did to one layer, and what still waits.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct LayerLaunch {
    pub(super) paused: bool,
    pub(super) frozen: bool,
    pub(super) waiting: WaitingLaunch,
}

/// The presses that wait: the state a toggle goes to, or that the action is to come.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct WaitingLaunch {
    pub(super) pause: Option<bool>,
    pub(super) freeze: Option<bool>,
    pub(super) launch: bool,
    pub(super) restart_scan: bool,
    pub(super) sync: bool,
    /// The Rate page's lit tile: a Sync Layer that comes at the layer's Change At.
    pub(super) rate_sync: bool,
    /// The layer's waiting scan came from this page's Scan Dir tiles, so it comes at Launch At.
    pub(super) scan: bool,
}

impl WaitingLaunch {
    pub(super) fn holds(&self, action: LaunchAction) -> bool {
        match action {
            LaunchAction::Pause => self.pause.is_some(),
            LaunchAction::Launch => self.launch,
            LaunchAction::Freeze => self.freeze.is_some(),
            LaunchAction::RestartScan => self.restart_scan,
            LaunchAction::Sync => self.sync,
        }
    }

    /// Whether an action waits that comes at Launch At and may land off the song's step grid.
    pub(super) fn starts_or_stops(&self) -> bool {
        self.pause.is_some() || self.freeze.is_some() || self.launch || self.restart_scan
    }

    fn take_back(&mut self, action: LaunchAction) {
        match action {
            LaunchAction::Pause => self.pause = None,
            LaunchAction::Launch => self.launch = false,
            LaunchAction::Freeze => self.freeze = None,
            LaunchAction::RestartScan => self.restart_scan = false,
            LaunchAction::Sync => self.sync = false,
        }
    }
}

/// Which waiting presses of a layer land at one place.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct DueLaunch {
    pub(super) starts_or_stops: bool,
    pub(super) sync: bool,
    pub(super) rate_sync: bool,
}

impl DueLaunch {
    pub(super) const ALL: Self = Self {
        starts_or_stops: true,
        sync: true,
        rate_sync: true,
    };
}

/// What landed at one place, as a bit mask of layers for each toast.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Landed([u8; 7]);

impl Landed {
    /// Each toast for one layer, and for `n` of them.
    const TOASTS: [[&'static str; 2]; 7] = [
        ["paused", "layers paused"],
        ["playing", "layers playing"],
        ["frozen", "layers frozen"],
        ["unfrozen", "layers unfrozen"],
        ["launched", "layers launched"],
        ["scan restart", "scans restarted"],
        ["in time", "layers in time"],
    ];

    fn note(&mut self, toast: usize, index: usize) {
        self.0[toast] |= 1 << index;
    }

    fn toast(&self) -> Option<String> {
        let (layers, [one, several]) = self
            .0
            .iter()
            .zip(Self::TOASTS)
            .rfind(|(layers, _)| **layers != 0)?;
        Some(match layers.count_ones() {
            1 => format!("L{} {one}", layers.trailing_zeros() + 1),
            count => format!("{count} {several}"),
        })
    }
}

impl LaunchAction {
    pub(crate) const fn label(self) -> &'static str {
        match self {
            Self::Pause => "Pause Layer",
            Self::Launch => "Launch Layer",
            Self::Freeze => "Freeze Grid",
            Self::RestartScan => "Restart Scan",
            Self::Sync => "Sync Layer",
        }
    }
}

impl NativeRunner {
    /// Whether `action` does anything on layer `index`: none on an empty layer, and Restart Scan
    /// only on one that scans.
    pub(super) fn launch_applies(&self, action: LaunchAction, index: usize) -> bool {
        !self.layer_is_empty(index)
            && (action != LaunchAction::RestartScan || self.layer_is_scanning(index))
    }

    /// Whether the layer scans as the player set it, a waiting change included.
    pub(super) fn layer_is_scanning(&self, index: usize) -> bool {
        self.layers
            .get(index)
            .is_some_and(|layer| layer.link_as_set().scan_mode == ScanMode::Scanning)
    }

    /// Whether Freeze Grid holds layer `index`'s world still.
    pub(super) fn world_is_frozen(&self, index: usize) -> bool {
        self.play_live.launch[index].frozen && self.layers[index].engine.state().moves_by_itself()
    }

    /// Whether layer `index` is where it would be had it run as it is now since Play, judged by
    /// its place and not by when it started: its steps, scan line, and what its behavior counts of
    /// them, each within its own cycle. Stopped, every layer is: Play starts them all together.
    pub(super) fn layer_is_in_time(&self, index: usize) -> bool {
        if !self.steps_are_running() {
            return true;
        }
        let step = u64::from(self.step_pulses_for_layer(index).max(1));
        let next = self.transport.swung_ppqn_pulse / step + 1;
        self.transport.layer_origins[index].is_multiple_of(step)
            && self.layers[index].engine.stands_at(next as usize)
    }

    /// A press of `action` on layer `index`, or with `all` on every layer it applies to: it waits
    /// for Launch At, or takes back the one that waits. Toggles all go to the state the pressed
    /// layer gets. A Sync Layer of one in time only puts its beats and bars back on the song.
    pub(super) fn press_launch(
        &mut self,
        action: LaunchAction,
        index: usize,
        all: bool,
    ) -> Result<(), String> {
        let pressed = self.play_live.launch[index];
        let takes_back = pressed.waiting.holds(action);
        let layers = (0..GRID_HEIGHT)
            .filter(|layer| *layer == index || all)
            .filter(|layer| self.launch_applies(action, *layer))
            .fold(0u8, |layers, layer| layers | 1 << layer);
        let mut waits = false;
        for layer in (0..GRID_HEIGHT).filter(|layer| layers >> layer & 1 == 1) {
            let in_time = action == LaunchAction::Sync && self.layer_is_in_time(layer);
            if in_time && !takes_back {
                self.count_from_the_song(layer);
            }
            let state = &mut self.play_live.launch[layer];
            state.waiting.take_back(action);
            if takes_back {
                continue;
            }
            let waiting = &mut state.waiting;
            match action {
                LaunchAction::Pause => {
                    waiting.pause = (state.paused == pressed.paused).then_some(!pressed.paused);
                }
                LaunchAction::Freeze => {
                    waiting.freeze = (state.frozen == pressed.frozen).then_some(!pressed.frozen);
                }
                LaunchAction::Launch => waiting.launch = true,
                LaunchAction::RestartScan => waiting.restart_scan = true,
                LaunchAction::Sync => waiting.sync = !in_time,
            }
            waits |= waiting.holds(action);
        }
        if waits && !self.steps_are_running() {
            let pulse = self.transport.swung_ppqn_pulse;
            let mut landed = Landed::default();
            for layer in (0..GRID_HEIGHT).filter(|layer| layers >> layer & 1 == 1) {
                self.land_launch(layer, pulse, DueLaunch::ALL, &mut landed)?;
            }
            self.toast_landed(landed);
            return Ok(());
        }
        let at = waits.then_some(self.launch_at);
        self.toast_waiting(index, all, takes_back, at);
        Ok(())
    }

    /// Puts the beats and bars of layer `index`, which is in time, back on the song's.
    pub(super) fn count_from_the_song(&mut self, index: usize) {
        self.transport.layer_origins[index] = 0;
        self.count_layer_steps(index);
    }

    /// Says what a press came to on layer `index` or on `all`: taken back, waiting for `at`, or
    /// nothing to do as it is in time already.
    pub(super) fn toast_waiting(
        &mut self,
        index: usize,
        all: bool,
        takes_back: bool,
        at: Option<ChangeAt>,
    ) {
        let (who, wait) = match all {
            true => ("All".into(), "wait"),
            false => (format!("L{}", index + 1), "waits"),
        };
        self.show_toast(match at {
            _ if takes_back => format!("{who} canceled"),
            Some(at) => format!("{who} {wait} for {}", at.wire_name()),
            None => format!("{who} in time"),
        });
    }

    pub(super) fn toast_landed(&mut self, landed: Landed) {
        if let Some(toast) = landed.toast() {
            self.show_toast(toast);
        }
    }

    /// Lands layer `index`'s waiting presses that are `due` at swung pulse `pulse`, before its step
    /// there plays: Pause and Freeze first, then Launch or Restart Scan, then Sync.
    pub(super) fn land_launch(
        &mut self,
        index: usize,
        pulse: u64,
        due: DueLaunch,
        landed: &mut Landed,
    ) -> Result<(), String> {
        let waiting = self.play_live.launch[index].waiting;
        let left = &mut self.play_live.launch[index].waiting;
        if due.starts_or_stops {
            *left = WaitingLaunch {
                sync: left.sync,
                rate_sync: left.rate_sync,
                scan: left.scan,
                ..WaitingLaunch::default()
            };
        }
        let syncs = due.sync && waiting.sync || due.rate_sync && waiting.rate_sync;
        left.sync &= !due.sync;
        left.rate_sync &= !due.rate_sync;
        if self.layer_is_empty(index) {
            return Ok(());
        }
        if due.starts_or_stops {
            if let Some(paused) = waiting.pause {
                self.set_layer_paused(index, paused);
                landed.note(usize::from(!paused), index);
            }
            if let Some(frozen) = waiting.freeze {
                self.play_live.launch[index].frozen = frozen;
                landed.note(2 + usize::from(!frozen), index);
            }
            if waiting.launch {
                self.launch_layer(index, pulse)?;
                landed.note(4, index);
            } else if waiting.restart_scan && self.layer_is_scanning(index) {
                self.start_layer_over(index, pulse);
                landed.note(5, index);
            }
        }
        if syncs {
            let step = self.start_layer_steps(index, 0, pulse);
            self.layers[index].engine.stand_at(step as usize);
            self.sync_page_rows(index);
            landed.note(6, index);
        }
        Ok(())
    }

    /// Before the transport rewinds while it plays, as an external Start or a resync makes it, what
    /// waits lands: a new start is a bar.
    pub(super) fn land_launches_before_rewind(&mut self) -> Result<(), String> {
        let pulse = self.transport.swung_ppqn_pulse;
        let mut landed = Landed::default();
        for index in 0..GRID_HEIGHT {
            self.land_launch(index, pulse, DueLaunch::ALL, &mut landed)?;
        }
        self.toast_landed(landed);
        Ok(())
    }

    /// A paused layer does what every layer does while the transport is paused: its notes end but
    /// for the live keys, its world and line stand still, and what it counts goes on by itself.
    fn set_layer_paused(&mut self, index: usize, paused: bool) {
        self.play_live.launch[index].paused = paused;
        if paused {
            self.drain_layer_for_pause(index);
        } else {
            self.layers[index].engine.catch_up();
        }
    }

    /// Launch Layer: the world and the line start over from their first step on `pulse`.
    fn launch_layer(&mut self, index: usize, pulse: u64) -> Result<(), String> {
        self.start_world_over(index)?;
        self.start_layer_over(index, pulse);
        self.sync_page_rows(index);
        self.mark_fast_autosave_dirty();
        Ok(())
    }

    /// Restart Scan, and the line of a launch: the layer's steps count from `pulse` with a fresh
    /// pass, under the Link and Step Rate the player set, also those that waited.
    pub(super) fn start_layer_over(&mut self, index: usize, pulse: u64) {
        self.take_up_waiting_step_rate(index);
        self.take_up_waiting_scan(index);
        self.start_layer_steps(index, pulse, pulse);
        self.layers[index].engine.start_count_over();
    }
}
