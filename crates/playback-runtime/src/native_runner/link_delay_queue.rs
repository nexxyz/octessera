//! A layer's Delay queue: each On, Hold and Off with a Delay or Retrig waits for its place inside
//! the step that played it, and lands there on the pulse it falls in, at its exact time on the
//! internal clock, on the first clock pulse at or after it on an external one. A tile plays like a
//! key: its Off, when it lands, drops what the tile still has waiting on the Off's instrument, its
//! Retrig copies and a delayed On. Nothing waits past the layer's next step: what is left then
//! goes, its releases played and its presses dropped, so a tile never plays after a later one.

use super::algorithm::{LandingRounds, LayerTick, LayerTicks};
use super::held_keys::{KeyEvent, KeyPress};
use super::link_step_span::{StepSpan, POSITIONS_PER_PULSE};
use super::live_keys::LiveFinger;
use super::modulation::RoutedMusicalEvents;
use super::{
    DelayedRoutedEvents, NativeRunner, RuntimeTransportState, SyncSource, INSTRUMENT_COUNT,
};

/// How far landing reaches: what falls before a layer's step starting at this queue position,
/// what falls before this straight pulse, or what this external clock pulse has reached.
#[derive(Clone, Copy, Debug)]
pub(super) enum LandingLimit {
    Step(u64),
    Pulse(u64),
    Reached(u64),
}

/// The tile, or scan lane, and the instrument slot of the Off `event` is.
fn released_tile(event: &KeyEvent) -> Option<(usize, usize)> {
    match event {
        KeyEvent::Release {
            slot,
            tile: Some(tile),
            ..
        } => in_tables(usize::from(*tile), usize::from(*slot)),
        _ => None,
    }
}

/// The tile and the instrument slot of the press of a tile `event` is.
fn pressed_tile(event: &KeyEvent) -> Option<(usize, usize)> {
    match event {
        KeyEvent::Press(press) => in_tables(usize::from(press.origin?), usize::from(press.slot)),
        _ => None,
    }
}

/// Removes the presses `drops` picks from `keys`, each with the lane bend its tile sent just
/// before it.
fn drop_presses(keys: &mut Vec<KeyEvent>, drops: impl Fn(&KeyEvent) -> bool) {
    let mut index = keys.len();
    while index > 0 {
        index -= 1;
        if !drops(&keys[index]) {
            continue;
        }
        keys.remove(index);
        if index > 0 && matches!(keys[index - 1], KeyEvent::LaneBend { .. }) {
            index -= 1;
            keys.remove(index);
        }
    }
}

fn in_tables(tile: usize, slot: usize) -> Option<(usize, usize)> {
    (tile < 64 && slot < INSTRUMENT_COUNT).then_some((tile, slot))
}

impl NativeRunner {
    /// The span of layer `index`'s step from its start, while the transport plays.
    pub(super) fn layer_step_span(&self, index: usize) -> Option<StepSpan> {
        let (_, step_start, end) = self.layer_step_bounds(index)?;
        (step_start < end).then(|| StepSpan::of_pulses(step_start, end))
    }

    /// The rest of layer `index`'s step from now, while the transport plays.
    pub(super) fn layer_rest_of_step(&self, index: usize) -> Option<StepSpan> {
        let (now, _, end) = self.layer_step_bounds(index)?;
        (now < end).then(|| StepSpan::of_pulses(now, end))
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

    /// How far layer `index`'s landing reaches at clock pulse `pulse`: on the internal clock what
    /// falls before the next pulse, placed by its offset. On an external one, whose next pulse
    /// time is unknown, what the pulse has reached, and on the last pulse before the layer's next
    /// step everything before that step, so no hit snaps onto the step's own pulse.
    pub(super) fn pulse_landing_limit(&self, index: usize, pulse: u64) -> LandingLimit {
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

    /// How far landing reaches on the internal clock before the step at warped pulse
    /// `step_start`: everything before it, at its own offset.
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
    /// the event instead of landing late, its releases before any press, even when the pulse
    /// holds another step time after the event's.
    pub(super) fn sounds_at_once(&self, index: usize, span: StepSpan, due: u64) -> bool {
        due == span.start()
            || (self.transport.sync_source == SyncSource::External
                || !self.transport.advancing_layers)
                && self.lands_before(
                    due,
                    self.pulse_landing_limit(index, self.transport.current_ppqn_pulse),
                )
    }

    /// Starts a routing: what it queues, a later Off of its tile drops.
    pub(super) fn start_link_routing(&mut self) {
        self.link_routings = self.link_routings.wrapping_add(1);
    }

    /// Queues `events` on layer `index` for each place in `places`, as a Retrig copy of the live
    /// key `live_finger` holds when one pressed them; each Retrig hit for the Arp learns its place.
    pub(super) fn queue_link_events(
        &mut self,
        index: usize,
        places: impl Iterator<Item = u64>,
        events: &RoutedMusicalEvents,
        live_finger: Option<LiveFinger>,
    ) {
        let routing = self.link_routings;
        let Some(queue) = self.delayed_link_events.get_mut(index) else {
            return;
        };
        #[cfg(test)]
        let queued = queue.len();
        queue.extend(places.map(|due| {
            let mut events = events.clone();
            for event in &mut events.keys {
                if let KeyEvent::Press(KeyPress {
                    arp_gap: Some(hit), ..
                }) = event
                {
                    hit.at = Some(due);
                }
            }
            DelayedRoutedEvents {
                due,
                routing,
                events,
                live_finger,
            }
        }));
        #[cfg(test)]
        if self.delayed_link_events[index].len() > queued {
            self.test_queued_releases
                .extend(events.keys.iter().filter_map(|event| match event {
                    KeyEvent::Release {
                        slot, pitch, tile, ..
                    } => Some((index, *slot, *pitch, *tile)),
                    _ => None,
                }));
        }
    }

    /// Drops what layer `index` has waiting of the tiles whose Offs among `keys` play now, sent by
    /// the current routing: the presses those tiles queued before it on the Offs' instruments.
    pub(super) fn drop_released_tiles(&mut self, index: usize, keys: &[KeyEvent]) {
        let mut released = [0_u16; 64];
        for (tile, slot) in keys.iter().filter_map(released_tile) {
            released[tile] |= 1 << slot;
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
                drop_presses(&mut entry.events.keys, |event| {
                    pressed_tile(event).is_some_and(|(tile, slot)| released[tile] >> slot & 1 == 1)
                });
            }
            !entry.events.is_empty()
        });
    }

    /// Lands what layer `index` has waiting before `limit` in time order, into `ticks` at its
    /// offset and in the round `rounds` gives its place, through its Arp, which plays its turns
    /// due by then: on the internal clock each place on its own, on an external one everything
    /// the pulse reached together. A drain a step's
    /// modulation left for the layer goes first, at the first place's time, and drops what waits.
    pub(super) fn land_link_events(
        &mut self,
        index: usize,
        limit: LandingLimit,
        rounds: LandingRounds,
        ticks: &mut LayerTicks,
    ) {
        let Some(mut next) = self.next_landing(index, limit) else {
            return;
        };
        let drained = self.take_pending_layer_drain(index);
        if !drained.is_empty() {
            let (round, phase) = rounds.of(next);
            ticks.push(LayerTick {
                offset: self.landing_offset_nanos(next),
                round,
                phase,
                events: drained,
            });
            return;
        }
        loop {
            let offset = self.landing_offset_nanos(next);
            let last = self.last_landing_at(index, limit, next);
            let mut landed = RoutedMusicalEvents::default();
            self.take_landed(index, next..=last, &mut landed);
            crate::pulse_stage_profile::lap(crate::pulse_stage_profile::PulseStage::Link);
            let events = self.play_through_arp(index, landed, Some(last));
            let (round, phase) = rounds.of(last);
            ticks.push(LayerTick {
                offset,
                round,
                phase,
                events,
            });
            let Some(due) = self.next_landing(index, limit) else {
                return;
            };
            next = due;
        }
    }

    /// What is left of layer `index`'s queue as its next step starts: its releases, which play
    /// now; its presses go, so a key whose later Retrig hits go with them stays in its Arp pool
    /// until its Off, or comes back into it if the window of its last hit landed closed already.
    pub(super) fn flush_link_events(&mut self, index: usize) -> Vec<KeyEvent> {
        let step = self.layer_step_span(index).map(StepSpan::start);
        self.flush_link_events_at(index, step)
    }

    /// What is left of layer `index`'s queue at `landed_before`, as at its next step: a hit
    /// whose first landed before then brings its key back.
    pub(super) fn flush_link_events_at(
        &mut self,
        index: usize,
        landed_before: Option<u64>,
    ) -> Vec<KeyEvent> {
        let drops_presses = self.delayed_link_events[index]
            .iter()
            .flat_map(|entry| &entry.events.keys)
            .any(|event| matches!(event, KeyEvent::Press(_)));
        if drops_presses {
            let returning: Vec<KeyPress> = self.delayed_link_events[index]
                .iter()
                .flat_map(|entry| &entry.events.keys)
                .filter_map(|event| match event {
                    KeyEvent::Press(press)
                        if press
                            .arp_gap
                            .zip(landed_before)
                            .is_some_and(|(hit, landed_before)| hit.first < landed_before) =>
                    {
                        Some(press.clone())
                    }
                    _ => None,
                })
                .collect();
            self.hold_arp_windows(index, returning, landed_before);
        }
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

    /// The last place of the group that starts at `next`: on the internal clock each place sounds
    /// alone, at its own time; on an external one every place the pulse reached sounds now,
    /// together.
    fn last_landing_at(&self, index: usize, limit: LandingLimit, next: u64) -> u64 {
        if self.transport.sync_source != SyncSource::External {
            return next;
        }
        let queued = self.delayed_link_events[index]
            .iter()
            .map(|entry| entry.due);
        queued
            .chain(self.waiting_arp_turns(index))
            .filter(|due| self.lands_before(*due, limit))
            .max()
            .unwrap_or(next)
    }

    /// Moves what layer `index` has waiting at the places `group` into `landed`, which sound
    /// together. Each Off there first drops the presses its tile queued before it on its
    /// instrument, there and later in the step.
    fn take_landed(
        &mut self,
        index: usize,
        group: std::ops::RangeInclusive<u64>,
        landed: &mut RoutedMusicalEvents,
    ) {
        let Some(queue) = self.delayed_link_events.get_mut(index) else {
            return;
        };
        let mut released = [[0_u64; INSTRUMENT_COUNT]; 64];
        for entry in queue.iter().filter(|entry| group.contains(&entry.due)) {
            for (tile, slot) in entry.events.keys.iter().filter_map(released_tile) {
                let by = &mut released[tile][slot];
                *by = (*by).max(entry.routing);
            }
        }
        queue.retain_mut(|entry| {
            let routing = entry.routing;
            drop_presses(&mut entry.events.keys, |event| {
                pressed_tile(event).is_some_and(|(tile, slot)| routing < released[tile][slot])
            });
            if !group.contains(&entry.due) {
                return !entry.events.is_empty();
            }
            landed.extend(std::mem::take(&mut entry.events));
            false
        });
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
