//! A layer's Delay queue: each On, Hold and Off with a Delay or Retrig waits for its place inside
//! the step that played it, and lands there on the pulse it falls in, at its exact time on the
//! internal clock, on the first clock pulse at or after it on an external one. A tile plays like a
//! key: its Off, when it lands, drops what the tile still has waiting, its Retrig copies and a
//! delayed On. Nothing waits past the layer's next step: what is left then goes, its releases
//! played and its presses dropped, so a tile never plays after a later one.

use super::algorithm::LayerTicks;
use super::held_keys::KeyEvent;
use super::link_step_span::{StepOffset, StepSpan, POSITIONS_PER_PULSE};
use super::live_keys::LiveFinger;
use super::modulation::RoutedMusicalEvents;
use super::{DelayedRoutedEvents, NativeRunner, RuntimeTransportState, SyncSource};

/// How far landing reaches: what falls before a layer's step starting at this queue position,
/// what falls before this straight pulse, or what this external clock pulse has reached.
#[derive(Clone, Copy, Debug)]
pub(super) enum LandingLimit {
    Step(u64),
    Pulse(u64),
    Reached(u64),
}

/// The tiles, or scan lanes, whose Offs are among `keys`, as a bit mask.
fn released_tiles(keys: &[KeyEvent]) -> u64 {
    keys.iter()
        .filter_map(|event| match event {
            KeyEvent::Release {
                tile: Some(tile), ..
            } => 1_u64.checked_shl(u32::from(*tile)),
            _ => None,
        })
        .fold(0, |tiles, tile| tiles | tile)
}

/// Drops from `keys` every press of a tile in the `tiles` bit mask.
fn drop_presses_of(keys: &mut Vec<KeyEvent>, tiles: u64) {
    keys.retain(|event| {
        !matches!(event, KeyEvent::Press(press)
            if press.origin.is_some_and(|tile| tiles >> tile & 1 == 1))
    });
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
        (start < end).then(|| StepSpan::of_pulses(start, step_start, end))
    }

    /// How far landing reaches at this pulse: on the internal clock what falls before the next
    /// pulse, placed by its offset; on an external one, whose next pulse time is unknown, what
    /// this pulse has reached.
    pub(super) fn pulse_landing_limit(&self) -> LandingLimit {
        let pulse = self.transport.current_ppqn_pulse;
        if self.transport.sync_source == SyncSource::External {
            LandingLimit::Reached(pulse)
        } else {
            LandingLimit::Pulse(pulse + 1)
        }
    }

    /// How far landing reaches before the step at warped pulse `step_start`: everything before it
    /// on the internal clock. On an external one nothing: what earlier pulses left would snap
    /// onto the step's own pulse, so it goes with what is left at the step.
    pub(super) fn step_landing_limit(&self, step_start: u64) -> Option<LandingLimit> {
        (self.transport.sync_source != SyncSource::External)
            .then_some(LandingLimit::Step(step_start * POSITIONS_PER_PULSE))
    }

    /// Starts a routing: what it queues, a later Off of its tile drops.
    pub(super) fn start_link_routing(&mut self) {
        self.link_routings = self.link_routings.wrapping_add(1);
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
        let routing = self.link_routings;
        let Some(queue) = self.delayed_link_events.get_mut(index) else {
            return;
        };
        queue.extend(places.map(|due| DelayedRoutedEvents {
            due,
            span,
            routing,
            events: events.clone(),
            live_finger,
        }));
    }

    /// Drops what layer `index` has waiting of the tiles whose Offs among `keys` play now, sent by
    /// the current routing: the presses those tiles queued before it.
    pub(super) fn drop_released_tiles(&mut self, index: usize, keys: &[KeyEvent]) {
        let tiles = released_tiles(keys);
        let routing = self.link_routings;
        if tiles == 0 {
            return;
        }
        let Some(queue) = self.delayed_link_events.get_mut(index) else {
            return;
        };
        queue.retain_mut(|entry| {
            if entry.routing < routing {
                drop_presses_of(&mut entry.events.keys, tiles);
            }
            !entry.events.is_empty()
        });
    }

    /// Lands what layer `index` has waiting before `limit` in time order, into `ticks` at its
    /// offset: what sounds at one time, places already past included, lands together through its
    /// Arp with the Arp turns due there. A drain a step's modulation left for the layer goes first
    /// and drops what waits.
    pub(super) fn land_link_events(
        &mut self,
        index: usize,
        limit: LandingLimit,
        ticks: &mut LayerTicks,
    ) {
        let Some(mut next) = self.next_landing(index, limit) else {
            return;
        };
        let drained = self.take_pending_layer_drain(index);
        if !drained.is_empty() {
            ticks.push((0, drained));
            return;
        }
        loop {
            let offset = self.landing_offset_nanos(next);
            let last = self.last_landing_at(index, limit, offset);
            let mut landed = RoutedMusicalEvents::default();
            let landed_at = self.take_landed(index, next..=last, &mut landed);
            let turns = self.take_arp_turns_through(index, last);
            let played = self.play_through_arp(index, landed, turns, landed_at);
            ticks.push((offset, played));
            let Some(due) = self.next_landing(index, limit) else {
                return;
            };
            next = due;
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
        let swing = self.transport.applied_swing;
        match limit {
            LandingLimit::Step(start) => due < start,
            LandingLimit::Pulse(pulse) => swing.position_before(due, POSITIONS_PER_PULSE, pulse),
            LandingLimit::Reached(pulse) => swing.position_reached(due, POSITIONS_PER_PULSE, pulse),
        }
    }

    /// The last place before `limit` that sounds `offset` after this pulse step's stamp: the
    /// places from the next one up to it sound together.
    fn last_landing_at(&self, index: usize, limit: LandingLimit, offset: u64) -> u64 {
        let queued = self.delayed_link_events[index]
            .iter()
            .map(|entry| entry.due);
        queued
            .chain(self.waiting_arp_turns(index))
            .filter(|due| self.lands_before(*due, limit))
            .filter(|due| self.landing_offset_nanos(*due) == offset)
            .max()
            .unwrap_or_default()
    }

    /// Moves what layer `index` has waiting at the places `group` into `landed`, which sound
    /// together, and returns how far into its step the first one is. Each Off there first drops
    /// the presses its tile queued before it, there and later in the step.
    fn take_landed(
        &mut self,
        index: usize,
        group: std::ops::RangeInclusive<u64>,
        landed: &mut RoutedMusicalEvents,
    ) -> StepOffset {
        let Some(queue) = self.delayed_link_events.get_mut(index) else {
            return StepOffset::default();
        };
        for at in 0..queue.len() {
            if !group.contains(&queue[at].due) {
                continue;
            }
            let (tiles, routing) = (released_tiles(&queue[at].events.keys), queue[at].routing);
            if tiles == 0 {
                continue;
            }
            for entry in queue.iter_mut().filter(|entry| entry.routing < routing) {
                drop_presses_of(&mut entry.events.keys, tiles);
            }
        }
        let first = *group.start();
        let mut offset = StepOffset::default();
        queue.retain_mut(|entry| {
            if !group.contains(&entry.due) {
                return !entry.events.is_empty();
            }
            if entry.due == first {
                offset = entry.span.offset_of(first);
            }
            landed.extend(std::mem::take(&mut entry.events));
            false
        });
        offset
    }

    /// How long after this pulse step's stamp queue position `due` sounds: nothing on an
    /// external clock, whose hits play on the pulse that reaches them.
    fn landing_offset_nanos(&self, due: u64) -> u64 {
        if self.transport.sync_source == SyncSource::External {
            return 0;
        }
        self.transport.applied_swing.position_offset_nanos(
            due,
            POSITIONS_PER_PULSE,
            self.transport.current_ppqn_pulse,
            self.clock_bpm(),
        )
    }
}
