//! A layer's Delay queue: each On, Hold and Off with a Delay or Retrig waits for its place inside
//! the step that played it, and lands there on the pulse it falls in, at its exact time. Nothing
//! waits past the layer's next step: what is left then goes, its releases played and its presses
//! dropped, so a tile never plays after a later one.

use super::algorithm::LayerTicks;
use super::held_keys::KeyEvent;
use super::live_keys::LiveFinger;
use super::modulation::RoutedMusicalEvents;
use super::{DelayedRoutedEvents, NativeRunner, RuntimeTransportState};
use crate::timing_units::LinkDelay;

/// Queue positions count warped pulses in this many parts, so every hit lands exactly: a Delay in
/// 24ths of a step, and the rest of the step split into up to nine even hits.
pub(super) const POSITIONS_PER_PULSE: u64 = 60_480;

/// Where on a layer's warped clock a step, or the rest of one, runs: from `start` up to `end`, in
/// queue positions, inside the step that starts at `step_start`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct StepSpan {
    start: u64,
    step_start: u64,
    end: u64,
}

impl StepSpan {
    /// The places of an event with `delay` and `retrigger_count`: its Delay into the span, then
    /// the rest of the span split into one even hit for the event and each of its copies.
    pub(super) fn hits(self, delay: LinkDelay, retrigger_count: u8) -> impl Iterator<Item = u64> {
        let first = self.start + (self.end - self.start) * delay.twenty_fourths() / 24;
        let hits = u64::from(retrigger_count) + 1;
        let rest = self.end - first;
        (0..hits).map(move |hit| first + rest * hit / hits)
    }

    /// The span of a step of `pulses` from warped pulse `step_start`.
    #[cfg(test)]
    pub(super) fn of_step(step_start: u64, pulses: u64) -> Self {
        let start = step_start * POSITIONS_PER_PULSE;
        Self {
            start,
            step_start: start,
            end: start + pulses * POSITIONS_PER_PULSE,
        }
    }

    pub(super) fn start(self) -> u64 {
        self.start
    }

    /// How far into the step `due` falls.
    fn offset_of(self, due: u64) -> StepOffset {
        StepOffset {
            into: due - self.step_start,
            length: self.end - self.step_start,
        }
    }

    /// Where in this step something lands that landed `offset` into an earlier one.
    pub(super) fn at(self, offset: StepOffset) -> u64 {
        if offset.into == 0 || offset.length == 0 {
            return self.step_start;
        }
        self.step_start + offset.into * (self.end - self.step_start) / offset.length
    }
}

/// How far into its step something landed: `into` of the step's `length`, in queue positions.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct StepOffset {
    into: u64,
    length: u64,
}

/// How far landing reaches: what falls before a layer's step starting at this queue position, or
/// what falls before this straight pulse.
#[derive(Clone, Copy, Debug)]
pub(super) enum LandingLimit {
    Step(u64),
    Pulse(u64),
}

impl NativeRunner {
    /// The span of layer `index`'s step from its start, while the transport plays.
    pub(super) fn layer_step_span(&self, index: usize) -> Option<StepSpan> {
        self.layer_span(index, false)
    }

    /// The rest of layer `index`'s step from now, while the transport plays.
    pub(super) fn layer_rest_of_step(&self, index: usize) -> Option<StepSpan> {
        self.layer_span(index, true)
    }

    fn layer_span(&self, index: usize, from_now: bool) -> Option<StepSpan> {
        if self.transport.transport != RuntimeTransportState::Playing {
            return None;
        }
        let now = self.transport.swung_ppqn_pulse;
        let into = self
            .transport
            .layer_pulse_accumulators
            .get(index)
            .copied()?;
        let step_start = now.saturating_sub(u64::from(into));
        let end = step_start + u64::from(self.step_pulses_for_layer(index));
        let start = if from_now { now } else { step_start };
        (start < end).then_some(StepSpan {
            start: start * POSITIONS_PER_PULSE,
            step_start: step_start * POSITIONS_PER_PULSE,
            end: end * POSITIONS_PER_PULSE,
        })
    }

    /// Queues `events` on layer `index` for each place in `places`, as a Retrig copy of the live
    /// key `live_finger` holds when one pressed them.
    pub(super) fn queue_link_events(
        &mut self,
        index: usize,
        span: StepSpan,
        places: impl Iterator<Item = u64>,
        events: &RoutedMusicalEvents,
        live_finger: Option<LiveFinger>,
    ) {
        #[cfg(test)]
        let events = &{
            let mut stamped = events.clone();
            super::held_keys::stamp_waiting(&mut stamped.keys, self.held_keys.trace.releases);
            stamped
        };
        let Some(queue) = self.delayed_link_events.get_mut(index) else {
            return;
        };
        queue.extend(places.map(|due| DelayedRoutedEvents {
            due,
            span,
            events: events.clone(),
            live_finger,
        }));
    }

    /// Lands what layer `index` has waiting before `limit` in time order, into `ticks` at its
    /// offset: what sounds at one time, places already past included, lands together through its
    /// Arp with the Arp turns due there. A drain a step's modulation left for the layer lands
    /// first.
    pub(super) fn land_link_events(
        &mut self,
        index: usize,
        limit: LandingLimit,
        ticks: &mut LayerTicks,
    ) {
        if self.next_landing(index, limit).is_none() {
            return;
        }
        let mut drained = self.take_pending_layer_drain(index);
        while let Some(first) = self.next_landing(index, limit) {
            let offset = self.landing_offset_nanos(first);
            let mut landed = RoutedMusicalEvents::default();
            let mut turns = Vec::new();
            let mut landed_at = None;
            while let Some(due) = self
                .next_landing(index, limit)
                .filter(|due| self.landing_offset_nanos(*due) == offset)
            {
                let (events, at) = self.take_landed(index, due);
                landed.extend(events);
                turns.extend(self.take_arp_turns_at(index, due));
                landed_at.get_or_insert(at);
            }
            let mut events = std::mem::take(&mut drained);
            let at = landed_at.unwrap_or_default();
            events.extend(self.play_through_arp(index, landed, turns, at));
            ticks.push((offset, events));
        }
        if !drained.is_empty() {
            ticks.push((0, drained));
        }
    }

    /// What is left of layer `index`'s queue as its next step starts: its releases, which play
    /// now; its presses and the Arp turns still waiting go.
    pub(super) fn flush_link_events(&mut self, index: usize) -> Vec<KeyEvent> {
        self.drop_waiting_arp_turns(index);
        self.clear_delayed_link_events_for_layer(index)
    }

    fn next_landing(&self, index: usize, limit: LandingLimit) -> Option<u64> {
        let queued = self
            .delayed_link_events
            .get(index)?
            .iter()
            .map(|entry| entry.due);
        queued
            .chain(self.waiting_arp_turns(index))
            .filter(|due| self.lands_before(*due, limit))
            .min()
    }

    fn lands_before(&self, due: u64, limit: LandingLimit) -> bool {
        match limit {
            LandingLimit::Step(start) => due < start,
            LandingLimit::Pulse(pulse) => {
                self.transport
                    .applied_swing
                    .position_before(due, POSITIONS_PER_PULSE, pulse)
            }
        }
    }

    fn take_landed(&mut self, index: usize, due: u64) -> (RoutedMusicalEvents, StepOffset) {
        let mut landed = RoutedMusicalEvents::default();
        let mut offset = StepOffset::default();
        if let Some(queue) = self.delayed_link_events.get_mut(index) {
            queue.retain(|entry| {
                if entry.due != due {
                    return true;
                }
                offset = entry.span.offset_of(due);
                landed.extend(entry.events.clone());
                false
            });
        }
        (landed, offset)
    }

    /// How long after this pulse step's stamp queue position `due` sounds.
    fn landing_offset_nanos(&self, due: u64) -> u64 {
        self.transport.applied_swing.position_offset_nanos(
            due,
            POSITIONS_PER_PULSE,
            self.transport.current_ppqn_pulse,
            self.clock_bpm(),
        )
    }
}
