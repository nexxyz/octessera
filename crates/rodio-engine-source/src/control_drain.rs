use super::{
    retired_audio_backlog::RetirementStore, DrainedControlEvents, EngineEvent, EngineEventReceiver,
    SynthEngine, RETIREMENT_CONTROL_BACKLOG_CAPACITY,
};
use crate::latest_controls::{LatestCandidate, LatestKey};
use crate::queue_types::QueueEventClass;
use crate::timed_events::TimedEvents;
use realtime_engine::synth::{
    ScalarMutation, BUS_COUNT, BUS_SLOTS_PER_BUS, GLOBAL_FX_SLOT_COUNT, INSTRUMENT_SLOT_COUNT,
    MAX_CONTROL_EVENTS_PER_CALLBACK,
};

const LATEST_CONTROL_BUDGET: usize = 32;

mod control_drain_events;
mod timed_musical;

pub(super) struct OwnerGenerations {
    pub(super) full: u64,
    pub(super) instrument: [u64; INSTRUMENT_SLOT_COUNT],
    pub(super) sample: [u64; INSTRUMENT_SLOT_COUNT],
    pub(super) bus_mixer: [u64; BUS_COUNT],
    pub(super) fx_bus: [[u64; BUS_SLOTS_PER_BUS]; BUS_COUNT],
    pub(super) global_fx: [u64; GLOBAL_FX_SLOT_COUNT],
}

impl Default for OwnerGenerations {
    fn default() -> Self {
        Self {
            full: 0,
            instrument: [0; INSTRUMENT_SLOT_COUNT],
            sample: [0; INSTRUMENT_SLOT_COUNT],
            bus_mixer: [0; BUS_COUNT],
            fx_bus: [[0; BUS_SLOTS_PER_BUS]; BUS_COUNT],
            global_fx: [0; GLOBAL_FX_SLOT_COUNT],
        }
    }
}

pub(super) struct ControlDrain<'a> {
    control_rx: &'a mut EngineEventReceiver,
    retirement: &'a mut RetirementStore,
    generations: &'a mut OwnerGenerations,
}

impl<'a> ControlDrain<'a> {
    pub(super) fn new(
        control_rx: &'a mut EngineEventReceiver,
        retirement: &'a mut RetirementStore,
        generations: &'a mut OwnerGenerations,
    ) -> Self {
        Self {
            control_rx,
            retirement,
            generations,
        }
    }

    pub(super) fn drain(
        &mut self,
        engine: &mut SynthEngine,
        timed: &mut TimedEvents,
    ) -> DrainedControlEvents {
        self.drain_with_source_event_clock(engine, None, timed)
    }

    #[cfg(feature = "routing-tree-executor")]
    pub(super) fn drain_routing_tree(
        &mut self,
        engine: &mut SynthEngine,
        source_event_sample_clock: u64,
        timed: &mut TimedEvents,
    ) -> DrainedControlEvents {
        self.drain_with_source_event_clock(engine, Some(source_event_sample_clock), timed)
    }

    fn drain_with_source_event_clock(
        &mut self,
        engine: &mut SynthEngine,
        source_event_sample_clock: Option<u64>,
        timed: &mut TimedEvents,
    ) -> DrainedControlEvents {
        #[cfg(not(feature = "routing-tree-executor"))]
        let _ = source_event_sample_clock;
        let mut drained = DrainedControlEvents::default();
        let mut work_units = 0;
        let mut owner_mutation_applied = false;
        let mut panic_processed = false;

        if let Some(EngineEvent::AllNotesOff) = self.control_rx.try_take_emergency() {
            panic_processed = true;
            timed.park.clear();
            work_units += 1;
            Self::apply_source_event(
                engine,
                source_event_sample_clock,
                SynthEngine::all_notes_off,
            );
            drained.control_events += 1;
        }

        drained.control_events +=
            self.apply_due_parked_events(engine, source_event_sample_clock, timed);

        let mut first_deferred = None;
        while work_units < LATEST_CONTROL_BUDGET {
            let Some(candidate) = self.control_rx.take_latest_candidate() else {
                break;
            };
            work_units += 1;
            if let LatestKey::MomentaryUpdate(_) = candidate.key {
                self.apply_latest_momentary(engine, candidate, &mut drained);
                continue;
            }
            match self.latest_owner_generation(candidate.key) {
                Some(owner) if candidate.generation < owner => {
                    self.control_rx.mark_latest_applied(candidate);
                }
                // Values waiting for their owner would otherwise be rescanned
                // until the budget runs out; one pass over the cells is enough.
                Some(owner) if candidate.generation > owner => {
                    if first_deferred == Some(candidate.key) {
                        break;
                    }
                    first_deferred.get_or_insert(candidate.key);
                }
                _ => {
                    self.apply_latest(engine, candidate);
                    self.control_rx.mark_latest_applied(candidate);
                    drained.config_events += 1;
                }
            }
        }

        while work_units < MAX_CONTROL_EVENTS_PER_CALLBACK {
            let retirement_ready = self
                .retirement
                .has_room(RETIREMENT_CONTROL_BACKLOG_CAPACITY);
            let allow_structural =
                retirement_ready && !owner_mutation_applied && !self.retirement.disconnected;
            let allow_emergency = !panic_processed;
            let allow_musical = !timed.park.is_full();
            let dequeue = self.control_rx.try_take_next_allowed(
                allow_emergency,
                allow_structural,
                allow_musical,
            );
            let dequeue = match dequeue {
                Ok(dequeue) => dequeue,
                Err(_) => break,
            };
            let class = dequeue.class;
            let event = match dequeue.event {
                Some(event) => event,
                None => {
                    let owner_waits = matches!(
                        class,
                        QueueEventClass::StructuralRetiring
                            | QueueEventClass::StructuralNonRetiring
                    );
                    if !owner_waits || !allow_musical {
                        break;
                    }
                    let Some(event) = self.control_rx.try_take_musical() else {
                        break;
                    };
                    work_units += 1;
                    drained.control_events += 1;
                    self.apply_musical_event(engine, event, source_event_sample_clock, timed);
                    continue;
                }
            };
            if class == QueueEventClass::Emergency {
                panic_processed = true;
                timed.park.clear();
                Self::apply_source_event(
                    engine,
                    source_event_sample_clock,
                    SynthEngine::all_notes_off,
                );
                work_units += 1;
                drained.control_events += 1;
                continue;
            }
            work_units += 1;
            drained.control_events += 1;
            owner_mutation_applied |= matches!(
                class,
                QueueEventClass::StructuralRetiring | QueueEventClass::StructuralNonRetiring
            );
            let stop_after = match class {
                QueueEventClass::Musical => {
                    self.apply_musical_event(engine, event, source_event_sample_clock, timed);
                    false
                }
                QueueEventClass::StructuralBarrier
                | QueueEventClass::StructuralNonRetiring
                | QueueEventClass::StructuralRetiring => {
                    self.apply_event(engine, event, &mut drained)
                }
                QueueEventClass::Emergency => false,
            };
            if stop_after {
                break;
            }
        }

        if work_units < MAX_CONTROL_EVENTS_PER_CALLBACK
            && !owner_mutation_applied
            && !self.retirement.disconnected
            && !self.control_rx.has_pending_structural()
            && self
                .retirement
                .has_room(RETIREMENT_CONTROL_BACKLOG_CAPACITY)
        {
            if let Some(event) = self.control_rx.try_take_preview() {
                drained.control_events += 1;
                self.apply_preview(engine, event, source_event_sample_clock);
            }
        }
        drained
    }

    fn apply_latest_momentary(
        &mut self,
        engine: &mut SynthEngine,
        candidate: LatestCandidate,
        drained: &mut DrainedControlEvents,
    ) {
        let Some(update) = candidate.momentary else {
            self.control_rx.mark_latest_applied(candidate);
            return;
        };
        if self.control_rx.latest_epoch_cancelled(candidate.generation) {
            self.control_rx.mark_latest_applied(candidate);
            return;
        }
        let applied = engine.apply_prepared_momentary_fx_update(update);
        if applied != ScalarMutation::Rejected
            || self.control_rx.latest_epoch_cancelled(candidate.generation)
        {
            self.control_rx.mark_latest_applied(candidate);
        }
        drained.config_events += 1;
    }
}
