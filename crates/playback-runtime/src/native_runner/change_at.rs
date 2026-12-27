//! When a change of a layer's speed or scan takes effect. While the transport runs, a scan setting
//! or a Step Rate is shown and saved at once, but with the layer's Change At at `beat` or `bar` it
//! plays on as it was up to its next beat or bar. There all that waits takes effect together: the
//! layer counts its steps from there, a scan line with a fresh pass and a Sequencer its page turns,
//! while the world goes on. At `step`, or stopped, a change acts at once. A layer the Rate page
//! resyncs starts over on a bar in the same way.

use super::link_retarget::LinkRouting;
use super::native_layer::NativeLayer;
use super::{
    NativeLinkLayer, NativeRunner, RuntimeTransportState, ScanAxis, ScanDirection, ScanMapping,
    ScanMode,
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

    /// Whether a change from `playing` to these settings waits. Change At itself starts no fresh
    /// pass, except away from `step`, where the line may be out of time.
    fn waits_after(&self, playing: &Self) -> bool {
        let scans = [self.mode, playing.mode].contains(&ScanMode::Scanning);
        let changes = playing.change_at == ChangeAt::Step
            || Self {
                change_at: playing.change_at,
                ..*self
            } != *playing;
        self.change_at != ChangeAt::Step && scans && changes
    }
}

impl NativeLayer {
    /// The Link as the player set it, with a scan that still waits.
    pub(super) fn link_as_set(&self) -> Cow<'_, NativeLinkLayer> {
        match &self.waiting_scan {
            None => Cow::Borrowed(&self.link),
            Some(scan) => {
                let mut link = self.link.clone();
                scan.put_in(&mut link);
                Cow::Owned(link)
            }
        }
    }

    /// Opens the Link for an edit: it holds what the player set, a waiting scan with it, until
    /// `settle_scan` gets the returned scan the layer plays.
    pub(super) fn open_link(&mut self) -> ScanSettings {
        let playing = ScanSettings::of(&self.link);
        if let Some(scan) = self.waiting_scan.take() {
            scan.put_in(&mut self.link);
        }
        playing
    }

    /// Change At as the player set it.
    fn change_at_as_set(&self) -> ChangeAt {
        let waiting = self.waiting_scan.as_ref();
        waiting.map_or(self.link.change_at, |scan| scan.change_at)
    }
}

impl NativeRunner {
    /// Whether a change can wait: not while stopped, where Play starts every layer over, nor
    /// before an external Start's first clock.
    fn steps_are_running(&self) -> bool {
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

    /// Closes an edit of layer `index`'s Link: a changed scan waits while the layer goes on
    /// `playing`, or holds from now on. At `step` no Step Rate goes on waiting either.
    pub(super) fn settle_scan(&mut self, index: usize, playing: ScanSettings) {
        let runs = self.steps_are_running();
        let layer = &mut self.layers[index];
        let set = ScanSettings::of(&layer.link);
        if runs && set.waits_after(&playing) {
            playing.put_in(&mut layer.link);
            layer.waiting_scan = Some(set);
        } else if set.change_at == ChangeAt::Step {
            self.take_up_waiting_step_rate(index);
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
        let profile = self.interpretation_profile_for_layer(index);
        self.layers[index]
            .engine
            .set_interpretation_profile(profile);
    }

    /// The swung pulse layer `index` starts over on next: its own beat or bar when a change waits,
    /// or the song's bar when the Rate page resyncs it.
    fn waited_pulse(&self, index: usize) -> Option<u64> {
        let stepped = self
            .transport
            .swung_ppqn_pulse
            .saturating_sub(u64::from(self.transport.unstepped_pulses));
        let origin = self.transport.layer_origins[index];
        let layer = &self.layers[index];
        let waits = layer.waiting_scan.is_some() || layer.waiting_step_rate.is_some();
        let change = waits.then(|| layer.change_at_as_set());
        let change = change.and_then(|at| at.next_after(stepped, origin));
        let resync = self.play_live.rate_resyncs[index].then_some(ChangeAt::Bar);
        let resync = resync.and_then(|bar| bar.next_after(stepped, 0));
        change.into_iter().chain(resync).min()
    }

    /// The earliest pulse a layer waits for, if the pulse step has reached it.
    pub(super) fn waited_pulse_reached(&self) -> Option<u64> {
        (0..self.layers.len())
            .filter_map(|index| self.waited_pulse(index))
            .min()
            .filter(|pulse| *pulse <= self.transport.swung_ppqn_pulse)
    }

    /// Starts the steps of every layer that waits for `pulse` over on it, before any step there
    /// plays. What an old scan leaves sounding ends with the layer's first step.
    pub(super) fn start_layers_waiting_for(&mut self, pulse: u64) {
        self.transport.step_modulation = true;
        for index in 0..self.layers.len() {
            if self.waited_pulse(index) != Some(pulse) {
                continue;
            }
            self.take_up_waiting_step_rate(index);
            self.take_up_waiting_scan(index);
            if self.play_live.rate_resyncs[index] && pulse.is_multiple_of(BAR_PULSES) {
                self.play_live.rate_resyncs[index] = false;
                self.resync_layer(index, pulse);
            } else {
                self.start_layer_steps(index, pulse);
                self.layers[index].engine.join_song(0);
            }
        }
        self.transport.step_modulation = false;
    }

    /// Counts layer `index`'s steps from `pulse`, which this pulse step reached but not played,
    /// with the first one on it.
    pub(super) fn start_layer_steps(&mut self, index: usize, pulse: u64) {
        let step = self.step_pulses_for_layer(index).max(1);
        let transport = &mut self.transport;
        transport.layer_origins[index] = pulse;
        transport.layer_ticks[index] = 0;
        transport.layer_counted_steps[index] = step;
        transport.layer_pulse_accumulators[index] =
            step + (transport.swung_ppqn_pulse - pulse) as u32;
    }
}
