//! When a change of a layer's speed, scan or page takes effect. While the transport runs, a scan
//! setting, a Step Rate or a page the player picks is shown and saved at once, but with the layer's
//! Change At at `beat` or `bar` it plays on as it was up to its next beat or bar. There all that waits
//! takes effect together: for a new speed or scan the layer's steps, its scan line and what its
//! behavior counts go to where they would be had it run this way since it started, while the world
//! goes on; then the picked page plays, and moves none of them. At `step`, or stopped, a change acts
//! at once, as a page picked while paused does.
//! What the Launch and Rate pages leave waiting lands here too, each at its own moment (see
//! `launch`).

use super::algorithm::{LandingRounds, LayerTick, LayerTicks, TickPhase};
use super::launch::{DueLaunch, Landed, WaitingLaunch};
use super::link_retarget::LinkRouting;
use super::link_step_span::POSITIONS_PER_PULSE;
use super::native_layer::NativeLayer;
use super::{
    NativeLinkLayer, NativeRunner, RuntimeTransportState, ScanAxis, ScanDirection, ScanMapping,
    ScanMode, SyncSource,
};
use crate::timing_units::{note_unit_from_pulses, note_unit_to_pulses, BAR_PULSES, BEAT_PULSES};
use std::borrow::Cow;

platform_core::wire_name_enum! {
    /// When a change takes effect while the transport runs: at once, heard from the layer's next
    /// step, or at the layer's next beat or bar.
    #[derive(Clone, Copy, Debug, Eq, PartialEq)]
    pub(crate) enum ChangeAt {
        Step => "step",
        Beat => "beat",
        Bar => "bar",
    }
}

impl ChangeAt {
    /// The first place after swung pulse `stepped` where a change lands on a layer whose steps
    /// count from `origin`: whole beats or bars after it; none at `step`, where nothing waits.
    fn next_after(self, stepped: u64, origin: u64) -> Option<u64> {
        let length = match self {
            Self::Step => return None,
            Self::Beat => BEAT_PULSES,
            Self::Bar => BAR_PULSES,
        };
        Some(stepped + length - (stepped + length - origin % length) % length)
    }
}

/// The Link settings that together make a layer's scan.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct ScanSettings {
    mode: ScanMode,
    axis: ScanAxis,
    unit_pulses: u32,
    direction: ScanDirection,
    change_at: ChangeAt,
    sections: u8,
    mapping: ScanMapping,
}

impl ScanSettings {
    fn of(link: &NativeLinkLayer) -> Self {
        Self {
            mode: link.scan_mode,
            axis: link.scan_axis,
            unit_pulses: note_unit_to_pulses(&link.scan_unit),
            direction: link.scan_direction,
            change_at: link.change_at,
            sections: link.scan_sections,
            mapping: link.scan_mapping,
        }
    }

    fn put_in(self, link: &mut NativeLinkLayer) {
        link.scan_mode = self.mode;
        link.scan_axis = self.axis;
        link.scan_unit = note_unit_from_pulses(self.unit_pulses).into();
        link.scan_direction = self.direction;
        link.change_at = self.change_at;
        link.scan_sections = self.sections;
        link.scan_mapping = self.mapping;
    }

    /// Whether a change from `playing` to these settings waits. Change At itself moves nothing,
    /// except away from `step`, where the line and what the behavior counts may be out of time.
    fn waits_after(&self, playing: &Self) -> bool {
        let scans = [self.mode, playing.mode].contains(&ScanMode::Scanning);
        let changes = Self {
            change_at: playing.change_at,
            ..*self
        } != *playing;
        self.change_at != ChangeAt::Step
            && (playing.change_at == ChangeAt::Step || scans && changes)
    }
}

/// A scan the player set that waits, for Launch At if its Scan Dir came from the Launch page.
#[derive(Clone, Copy, Debug)]
pub(super) struct WaitingScan {
    set: ScanSettings,
    at_launch: bool,
}

/// A layer's scan as an edit of its Link found it: what the layer plays, and what waited.
#[derive(Clone, Copy, Debug)]
pub(super) struct OpenScan {
    playing: ScanSettings,
    waited: Option<WaitingScan>,
}

impl NativeLayer {
    /// The Link as the player set it, with a scan that still waits.
    pub(super) fn link_as_set(&self) -> Cow<'_, NativeLinkLayer> {
        match &self.waiting_scan {
            None => Cow::Borrowed(&self.link),
            Some(scan) => {
                let mut link = self.link.clone();
                scan.set.put_in(&mut link);
                Cow::Owned(link)
            }
        }
    }

    /// Opens the Link for an edit: it holds what the player set, a waiting scan with it, until
    /// `settle_scan` gets the returned scans.
    pub(super) fn open_link(&mut self) -> OpenScan {
        let playing = ScanSettings::of(&self.link);
        let waited = self.waiting_scan.take();
        waited
            .map_or(playing, |scan| scan.set)
            .put_in(&mut self.link);
        OpenScan { playing, waited }
    }

    /// Change At as the player set it.
    pub(super) fn change_at_as_set(&self) -> ChangeAt {
        let waiting = self.waiting_scan.as_ref();
        waiting.map_or(self.link.change_at, |scan| scan.set.change_at)
    }

    /// Whether a Scan Dir from the Launch page waits, with all that waits, for Launch At.
    fn scan_waits_for_launch(&self) -> bool {
        self.waiting_scan.is_some_and(|scan| scan.at_launch)
    }
}

impl NativeRunner {
    /// Whether a change can wait: not while stopped, where Play starts every layer over, nor
    /// before an external Start's first clock.
    pub(super) fn steps_are_running(&self) -> bool {
        self.transport.transport != RuntimeTransportState::Stopped
            && !self.transport.awaiting_external_downbeat
    }

    /// Sets layer `index`'s Build Step Rate, which waits as a scan setting does unless the layer
    /// scans, as it then steps at its Scan Unit; true when it changed.
    pub(super) fn set_layer_step_rate_pulses(&mut self, index: usize, pulses: u32) -> bool {
        if index >= self.layers.len() || self.step_rate_as_set(index) == pulses {
            return false;
        }
        let layer = &self.layers[index];
        let waits = self.steps_are_running()
            && layer.link.scan_mode != ScanMode::Scanning
            && layer.change_at_as_set() != ChangeAt::Step
            && self.layer_step_rate_pulses(index) != pulses;
        self.layers[index].waiting_step_rate = Some(pulses);
        if !waits {
            self.take_up_waiting_step_rate(index);
        }
        true
    }

    /// Layer `index`'s Build Step Rate as the player set it, also one that still waits.
    pub(super) fn step_rate_as_set(&self, index: usize) -> u32 {
        let waiting = self.layers.get(index).and_then(|one| one.waiting_step_rate);
        waiting.unwrap_or_else(|| self.layer_step_rate_pulses(index))
    }

    /// Lets layer `index` step at the Step Rate that waited.
    pub(super) fn take_up_waiting_step_rate(&mut self, index: usize) {
        if let Some(pulses) = self.layers[index].waiting_step_rate.take() {
            self.transport.layer_algorithm_step_pulses[index] = pulses;
        }
    }

    /// Has layer `index` play page `page`, which the player picked: it waits as a scan setting does,
    /// but acts at once while the transport is paused, and the page that plays takes a waiting one
    /// back.
    pub(super) fn pick_page(&mut self, index: usize, page: (usize, usize)) {
        let plays =
            self.steps_are_running() && self.transport.transport != RuntimeTransportState::Paused;
        let layer = &mut self.layers[index];
        let pages = layer.engine.state().pages();
        layer.waiting_page = pages
            .map(|pages| (pages.fitted(page), pages.playing))
            .and_then(|(page, playing)| (page != playing).then_some(page));
        if !plays || layer.change_at_as_set() == ChangeAt::Step {
            self.take_up_waiting_page(index);
        }
    }

    /// Lets layer `index` play the page that waited, if one did.
    pub(super) fn take_up_waiting_page(&mut self, index: usize) {
        let layer = &mut self.layers[index];
        if let Some(page) = layer.waiting_page.take() {
            layer.engine.turn_page(page);
        }
    }

    /// Closes an edit of layer `index`'s Link: a changed scan waits while the layer goes on as it
    /// played, or holds from now on. At `step` no Step Rate or page goes on waiting either. A Scan
    /// Dir from the Launch page waits for Launch At instead, with a scan and Step Rate that wait,
    /// until another is set. An edit that leaves the scan alone leaves what waits alone.
    pub(super) fn settle_scan(&mut self, index: usize, open: OpenScan) {
        let runs = self.steps_are_running();
        let playing = open.playing;
        let layer = &mut self.layers[index];
        let set = ScanSettings::of(&layer.link);
        let before = open.waited.map_or(playing, |scan| scan.set);
        let from_page = self.play_live.scan_edits_at_launch
            || set.direction == before.direction && open.waited.is_some_and(|scan| scan.at_launch);
        let at_launch = from_page && set.direction != playing.direction;
        let edited = set != before;
        let waits = match (edited, at_launch) {
            (false, _) => set != playing,
            (true, true) => runs && self.launch_at != ChangeAt::Step && set != playing,
            (true, false) => runs && set.waits_after(&playing),
        };
        if waits {
            playing.put_in(&mut layer.link);
            layer.waiting_scan = Some(WaitingScan { set, at_launch });
        } else if set.change_at == ChangeAt::Step {
            self.take_up_waiting_step_rate(index);
            self.take_up_waiting_page(index);
        }
    }

    /// Lets layer `index` play the scan that waited, if one did.
    pub(super) fn take_up_waiting_scan(&mut self, index: usize) {
        let layer = &mut self.layers[index];
        if layer.waiting_scan.is_none() {
            return;
        }
        let before = LinkRouting::of(&layer.link);
        layer.open_link();
        self.apply_link_change(index, before);
        self.refresh_layer_link(index);
    }

    /// The swung pulse the layers' steps have played up to.
    fn stepped_pulse(&self) -> u64 {
        let transport = &self.transport;
        transport
            .swung_ppqn_pulse
            .saturating_sub(u64::from(transport.unstepped_pulses))
    }

    /// The swung pulse of layer `index`'s next step.
    fn next_step_pulse(&self, index: usize) -> u64 {
        let ahead = self.transport.swung_ppqn_pulse + u64::from(self.step_pulses_for_layer(index));
        ahead.saturating_sub(u64::from(self.transport.layer_pulse_accumulators[index]))
    }

    /// The swung pulses layer `index`'s waiting Link change and page land on: its own next beat or
    /// bar, by its Change At, or for the Link by Launch At when the Launch page set it.
    fn waited_changes(&self, index: usize) -> [Option<u64>; 2] {
        let layer = &self.layers[index];
        let lands = |at: ChangeAt| {
            let own = at.next_after(self.stepped_pulse(), self.transport.layer_origins[index]);
            own.unwrap_or_else(|| self.next_step_pulse(index))
        };
        let link_at = match layer.scan_waits_for_launch() {
            true => self.launch_at,
            false => layer.change_at_as_set(),
        };
        let link_waits = layer.waiting_scan.is_some() || layer.waiting_step_rate.is_some();
        [
            link_waits.then(|| lands(link_at)),
            layer.waiting_page.map(|_| lands(layer.change_at_as_set())),
        ]
    }

    /// The swung pulses layer `index`'s waiting presses land on, those that start or stop it, a
    /// Sync Layer and the Rate page's: the song's next beat or bar, or at `step` the layer's next
    /// step, which for Sync Layer is the next on the song's grid.
    fn waited_launches(&self, index: usize) -> [Option<u64>; 3] {
        let waiting = self.play_live.launch[index].waiting;
        let stepped = self.stepped_pulse();
        let starts_or_stops = waiting.starts_or_stops().then(|| {
            let song = self.launch_at.next_after(stepped, 0);
            song.unwrap_or_else(|| self.next_step_pulse(index))
        });
        let sync = waiting.sync.then(|| {
            let step = u64::from(self.step_pulses_for_layer(index).max(1));
            let song = self.launch_at.next_after(stepped, 0);
            song.unwrap_or((stepped / step + 1) * step)
        });
        let rate_sync = waiting.rate_sync.then(|| {
            let song = self.layers[index].change_at_as_set().next_after(stepped, 0);
            song.unwrap_or_else(|| self.next_step_pulse(index))
        });
        [starts_or_stops, sync, rate_sync]
    }

    /// Whether something the player set waits for a step, beat or bar: a layer's change or launch, or
    /// a new swing, which comes at the next beat.
    pub(super) fn change_is_queued(&self) -> bool {
        (0..self.layers.len()).any(|index| self.anything_waits(index))
            || self.transport.transport == RuntimeTransportState::Playing
                && self.swing() != self.transport.applied_swing
    }

    fn anything_waits(&self, index: usize) -> bool {
        let layer = &self.layers[index];
        layer.waiting_scan.is_some()
            || layer.waiting_step_rate.is_some()
            || layer.waiting_page.is_some()
            || self.play_live.launch[index].waiting != WaitingLaunch::default()
    }

    /// The earliest pulse a layer waits for, if the pulse step has reached it.
    pub(super) fn waited_pulse_reached(&self) -> Option<u64> {
        (0..self.layers.len())
            .filter(|index| self.anything_waits(*index))
            .flat_map(|index| {
                let launches = self.waited_launches(index);
                launches.into_iter().chain(self.waited_changes(index))
            })
            .flatten()
            .min()
            .filter(|pulse| *pulse <= self.transport.swung_ppqn_pulse)
    }

    /// Lands what every layer waits for at `pulse`, before any step there plays: a Link change, a
    /// page after it, so that it stays, then the presses of the Launch and Rate pages. The notes that
    /// ends stop on `pulse`, after what the layer still had to play before it; `earlier` is the round
    /// of the last step time.
    pub(super) fn land_what_waits(
        &mut self,
        pulse: u64,
        earlier: Option<u64>,
        layer_ticks: &mut [LayerTicks],
    ) -> Result<(), String> {
        let round = (2 * pulse * POSITIONS_PER_PULSE).max(earlier.map_or(0, |e| e + 2));
        let rest = (self.transport.swung_ppqn_pulse - pulse) as u32;
        let mut landed = Landed::default();
        for (index, ticks) in layer_ticks.iter_mut().enumerate() {
            let [link, page] = self.waited_changes(index).map(|at| at == Some(pulse));
            let [starts_or_stops, sync, rate_sync] =
                self.waited_launches(index).map(|at| at == Some(pulse));
            let due = DueLaunch {
                starts_or_stops,
                sync,
                rate_sync,
            };
            if !link && !page && due == DueLaunch::default() {
                continue;
            }
            if self.transport.sync_source != SyncSource::External {
                let landing = LandingRounds::Between {
                    after: earlier,
                    before: round,
                };
                self.land_link_events(index, Self::step_landing_limit(pulse), landing, ticks);
            }
            self.transport.step_modulation = true;
            if link {
                self.land_link_change(index, pulse);
            }
            if page {
                self.take_up_waiting_page(index);
            }
            let launched = self.land_launch(index, pulse, due, &mut landed);
            self.transport.step_modulation = false;
            launched?;
            ticks.push(LayerTick {
                offset: self.swing_offset_nanos(rest),
                round,
                phase: TickPhase::Drain,
                events: self.take_pending_layer_drain(index),
            });
        }
        self.toast_landed(landed);
        Ok(())
    }

    /// A Scan Dir from the Launch page that comes to land at `step` turns the line where it is, and
    /// a Scan Unit that waited with it goes on in the layer's time;
    /// every other change puts the layer where it would be had it run this way since its origin.
    fn land_link_change(&mut self, index: usize, pulse: u64) {
        if self.layers[index].scan_waits_for_launch() && self.launch_at == ChangeAt::Step {
            self.play_live.scan_edits_at_launch = true;
            self.take_up_waiting_scan(index);
            self.play_live.scan_edits_at_launch = false;
            self.start_layer_steps(index, self.transport.layer_origins[index], pulse);
        } else {
            self.take_up_waiting_step_rate(index);
            self.take_up_waiting_scan(index);
            self.put_layer_in_time(index, self.transport.layer_origins[index], pulse);
        }
    }

    /// Puts layer `index`'s steps, scan line and what its behavior counts where they would be on
    /// `pulse` had it run as it is now since `origin`.
    pub(super) fn put_layer_in_time(&mut self, index: usize, origin: u64, pulse: u64) {
        let step = self.start_layer_steps(index, origin, pulse);
        self.layers[index].engine.stand_at(step as usize);
    }

    /// Counts layer `index`'s steps from `origin`, with the next one the first from `pulse` on,
    /// which this pulse step reached but not played. Returns that step's number.
    pub(super) fn start_layer_steps(&mut self, index: usize, origin: u64, pulse: u64) -> u64 {
        let step = self.step_pulses_for_layer(index).max(1);
        let transport = &mut self.transport;
        let next = (pulse - origin).div_ceil(u64::from(step));
        let next_pulse = origin + next * u64::from(step);
        transport.layer_origins[index] = origin;
        transport.layer_ticks[index] = next;
        transport.layer_counted_steps[index] = step;
        transport.layer_pulse_accumulators[index] =
            (u64::from(step) + transport.swung_ppqn_pulse - next_pulse) as u32;
        next
    }
}
