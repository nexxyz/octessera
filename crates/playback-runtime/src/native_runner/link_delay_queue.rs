//! A layer's Delay queue: each On, Hold and Off with a Delay or Retrig waits for its place inside
//! the step that played it, and lands there on the pulse it falls in, at its exact time on the
//! internal clock, on the first clock pulse at or after it on an external one. A tile plays like a
//! key: its Off, when it lands, drops what the tile still has waiting on the Off's instrument, its
//! Retrig copies and a delayed On. Nothing waits past the layer's next step: what is left then
//! goes, its releases played and its presses dropped, so a tile never plays after a later one.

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

/// The tile, or scan lane, and the instrument of the Off `event` is, as a tile index and a slot
/// bit.
fn released_tile(event: &KeyEvent) -> Option<(usize, u16)> {
    match event {
        KeyEvent::Release {
            slot,
            tile: Some(tile),
            ..
        } => Some((usize::from(*tile), 1_u16.checked_shl(u32::from(*slot))?))
            .filter(|(tile, _)| *tile < 64),
        _ => None,
    }
}

/// The press of a tile `event` is, as a tile index and a slot bit.
fn pressed_tile(event: &KeyEvent) -> Option<(usize, u16)> {
    match event {
        KeyEvent::Press(press) => {
            let tile = usize::from(press.origin?);
            let slot = 1_u16.checked_shl(u32::from(press.slot))?;
            (tile < 64).then_some((tile, slot))
        }
        _ => None,
    }
}

impl NativeRunner {
    /// The span of layer `index`'s step from its start, while the transport plays.
    pub(super) fn layer_step_span(&self, index: usize) -> Option<StepSpan> {
        let (_, step_start, end) = self.layer_step_bounds(index)?;
        (step_start < end).then(|| StepSpan::of_pulses(step_start, step_start, end))
    }

    /// The rest of layer `index`'s step from now, while the transport plays.
    pub(super) fn layer_rest_of_step(&self, index: usize) -> Option<StepSpan> {
        let (now, step_start, end) = self.layer_step_bounds(index)?;
        (now < end).then(|| StepSpan::of_pulses(now, step_start, end))
    }

    /// Now, and where layer `index`'s step starts and ends, in warped pulses, while the transport
    /// plays; before an external clock's first pulse after Start no step has begun.
    fn layer_step_bounds(&self, index: usize) -> Option<(u64, u64, u64)> {
        if self.transport.transport != RuntimeTransportState::Playing
            || self.transport.awaiting_external_downbeat
        {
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
        Some((now, step_start, end))
    }

    /// How far layer `index`'s landing reaches at this pulse: on the internal clock what falls
    /// before the next pulse, placed by its offset. On an external one, whose next pulse time is
    /// unknown, what this pulse has reached, and on the last pulse before the layer's next step
    /// everything before that step, so no hit snaps onto the step's own pulse.
    pub(super) fn pulse_landing_limit(&self, index: usize) -> LandingLimit {
        let pulse = self.transport.current_ppqn_pulse;
        if self.transport.sync_source != SyncSource::External {
            return LandingLimit::Pulse(pulse + 1);
        }
        let into = self.transport.layer_pulse_accumulators[index];
        let next_step = self
            .transport
            .swung_ppqn_pulse
            .saturating_sub(u64::from(into))
            + u64::from(self.step_pulses_for_layer(index));
        if self.transport.applied_swing.sounding_pulse(next_step) <= pulse + 1 {
            LandingLimit::Step(next_step * POSITIONS_PER_PULSE)
        } else {
            LandingLimit::Reached(pulse)
        }
    }

    /// How far landing reaches before the step at warped pulse `step_start`: everything before it,
    /// at its own offset on the internal clock. On an external one the pulse before the step has
    /// landed it already, but a clock read of several pulses or a swing change can leave some
    /// that lands now, ahead of the step.
    pub(super) fn step_landing_limit(step_start: u64) -> LandingLimit {
        LandingLimit::Step(step_start * POSITIONS_PER_PULSE)
    }

    /// Whether `span` has a clock pulse for a hit after the one its start plays on: always on the
    /// internal clock; on an external one only when the next step's pulse comes later than the
    /// pulse after the start's.
    pub(super) fn span_fits_later_hits(&self, span: StepSpan) -> bool {
        if self.transport.sync_source != SyncSource::External {
            return true;
        }
        let swing = self.transport.applied_swing;
        let (start, end) = span.pulses();
        swing.sounding_pulse(end) > swing.sounding_pulse(start) + 1
    }

    /// Whether a hit at `due` of an event routed into `span` on layer `index` sounds at once, with
    /// the event: at the span's start, and anywhere this clock pulse lands on an external clock or
    /// for an event routed between pulses, whose pulse is already sent, so it plays as one hit with
    /// the event instead of landing late, its releases before any press.
    pub(super) fn sounds_at_once(&self, index: usize, span: StepSpan, due: u64) -> bool {
        due == span.start()
            || (self.transport.sync_source == SyncSource::External
                || !self.transport.advancing_layers)
                && self.lands_before(due, self.pulse_landing_limit(index))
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
    /// the current routing: the presses those tiles queued before it on the Offs' instruments.
    pub(super) fn drop_released_tiles(&mut self, index: usize, keys: &[KeyEvent]) {
        let mut released = [0_u16; 64];
        for (tile, slot) in keys.iter().filter_map(released_tile) {
            released[tile] |= slot;
        }
        let routing = self.link_routings;
        if released == [0; 64] {
            return;
        }
        let Some(queue) = self.delayed_link_events.get_mut(index) else {
            return;
        };
        queue.retain_mut(|entry| {
            if entry.routing < routing {
                entry.events.keys.retain(|event| {
                    !pressed_tile(event).is_some_and(|(tile, slot)| released[tile] & slot != 0)
                });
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
            let last = self.last_landing_at(index, limit, next, offset);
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

    /// The last place of the group that starts at `next` and sounds `offset` after this pulse
    /// step's stamp: a place still to come sounds alone, while every place already reached
    /// sounds now, together.
    fn last_landing_at(&self, index: usize, limit: LandingLimit, next: u64, offset: u64) -> u64 {
        if offset != 0 {
            return next;
        }
        let external = self.transport.sync_source == SyncSource::External;
        let pulse = self.transport.current_ppqn_pulse;
        let swing = self.transport.applied_swing;
        let queued = self.delayed_link_events[index]
            .iter()
            .map(|entry| entry.due);
        queued
            .chain(self.waiting_arp_turns(index))
            .filter(|due| self.lands_before(*due, limit))
            .filter(|due| external || swing.position_reached(*due, POSITIONS_PER_PULSE, pulse))
            .max()
            .unwrap_or(next)
    }

    /// Moves what layer `index` has waiting at the places `group` into `landed`, which sound
    /// together, and returns how far into its step the first one is. Each Off there first drops
    /// the presses its tile queued before it on its instrument, there and later in the step.
    fn take_landed(
        &mut self,
        index: usize,
        group: std::ops::RangeInclusive<u64>,
        landed: &mut RoutedMusicalEvents,
    ) -> StepOffset {
        let Some(queue) = self.delayed_link_events.get_mut(index) else {
            return StepOffset::default();
        };
        let mut released = [(0_u16, 0_u64); 64];
        for entry in queue.iter().filter(|entry| group.contains(&entry.due)) {
            for (tile, slot) in entry.events.keys.iter().filter_map(released_tile) {
                let (slots, by) = &mut released[tile];
                *slots |= slot;
                *by = (*by).max(entry.routing);
            }
        }
        let first = *group.start();
        let mut offset = StepOffset::default();
        queue.retain_mut(|entry| {
            let routing = entry.routing;
            entry.events.keys.retain(|event| {
                !pressed_tile(event).is_some_and(|(tile, slot)| {
                    let (slots, by) = released[tile];
                    slots & slot != 0 && routing < by
                })
            });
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
