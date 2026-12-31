use super::super::routing_tree::executor::RoutingTreeAssignment;
use super::super::routing_tree::worker::RoutingTreeWorkerContext;
use super::super::source_worker_health::SourceWorkerHealth;
use super::super::source_worker_protocol::{
    RoutingTreeWork, SourceWorkerRenderDisposition, WorkStamp,
};
use super::super::{SynthEngine, BLOCK_SLOT_SCRATCH_FRAMES};
use super::{OwnerLease, SourceWorkerRuntime};
use std::time::{Duration, Instant};

impl SourceWorkerRuntime {
    pub(in crate::synth::engine) fn prime_routing_tree(
        &mut self,
        engine: &mut SynthEngine,
        frames: usize,
    ) -> bool {
        if !self.dispatch_routing_tree(engine, frames, engine.sample_clock) {
            return false;
        }
        self.routing_absolute_deadline = None;
        self.collect_routing_tree_output_by(engine, Instant::now() + Duration::from_secs(1))
            .is_some()
    }

    pub(in crate::synth::engine) fn render_routing_tree_persistent_block<F>(
        &mut self,
        engine: &mut SynthEngine,
        frames: usize,
        left: &mut [f32],
        right: &mut [f32],
        apply_controls: Option<F>,
    ) -> SourceWorkerRenderDisposition
    where
        F: FnOnce(&mut SynthEngine) -> Result<(), ()>,
    {
        if frames == 0
            || frames > self.lookahead_frames
            || frames > BLOCK_SLOT_SCRATCH_FRAMES
            || left.len() < frames
            || right.len() < frames
        {
            self.latch_invalid_block();
            return SourceWorkerRenderDisposition::Fatal;
        }
        if self.health.status() != SourceWorkerHealth::Healthy {
            self.accept_available_completions();
            return if self.health.status().is_recovering() {
                SourceWorkerRenderDisposition::Recovering
            } else {
                self.routing_tree_failure_disposition()
            };
        }
        if self.expected_stamp.is_some() && self.collect_routing_tree_output(engine).is_none() {
            return self.routing_tree_failure_disposition();
        }
        let dispatch_sample_clock = if std::mem::take(&mut self.routing_tree_reprime_pending) {
            engine.sample_clock
        } else {
            engine.sample_clock.saturating_add(frames as u64)
        };
        let output_stamp = self.routing_output_stamp.take();
        if let Some(_output_stamp) = output_stamp {
            let outputs = &self.routing_output_spares;
            for frame in 0..frames {
                left[frame] = outputs[0].left[frame] + outputs[1].left[frame];
                right[frame] = outputs[0].right[frame] + outputs[1].right[frame];
                engine.block_slot_scratch.source_active[frame] =
                    outputs[0].source_active[frame] || outputs[1].source_active[frame];
                engine.block_slot_scratch.bus_active[frame] =
                    outputs[0].bus_active[frame] || outputs[1].bus_active[frame];
            }
            engine.set_routing_tree_profile([&outputs[0], &outputs[1]]);
            #[cfg(any(test, feature = "test-support"))]
            if let Some(probe) = self.routing_tree_probe.as_ref() {
                probe.record_coordinator(
                    _output_stamp.quantum_sequence,
                    _output_stamp.base_sample_clock,
                );
            }
            engine.finish_master_block(frames, left, right);
        }
        if apply_controls.is_some()
            || engine.instrument_param_glides.moves_sample_voices()
            || engine.device_budget_overrun
        {
            let Some(()) =
                self.with_routing_tree_controls_ready(engine, dispatch_sample_clock, |engine| {
                    if let Some(apply_controls) = apply_controls {
                        apply_controls(engine)?;
                    }
                    engine.enforce_pending_device_budget();
                    engine.advance_instrument_param_glides(frames);
                    Ok(())
                })
            else {
                self.latch_completion_failure();
                return SourceWorkerRenderDisposition::Fatal;
            };
        } else {
            engine.advance_instrument_param_glides(frames);
        }
        if output_stamp.is_none() {
            if !self.dispatch_routing_tree(engine, frames, dispatch_sample_clock) {
                return self.routing_tree_failure_disposition();
            }
            engine.advance_dispatched_mix_gain_ramps(frames);
            return SourceWorkerRenderDisposition::Recovering;
        }
        if !engine.routing_tree_assignment_is_valid() {
            self.latch_invalid_block();
            return SourceWorkerRenderDisposition::Fatal;
        }
        if !self.dispatch_routing_tree(engine, frames, dispatch_sample_clock) {
            self.accept_available_completions();
            return self.routing_tree_failure_disposition();
        }
        engine.advance_dispatched_mix_gain_ramps(frames);
        SourceWorkerRenderDisposition::Fresh
    }

    fn dispatch_routing_tree(
        &mut self,
        engine: &SynthEngine,
        frames: usize,
        base_sample_clock: u64,
    ) -> bool {
        self.routing_absolute_deadline = None;
        if self.expected_stamp.is_some()
            || !self.home_is_ready()
            || !engine.routing_tree_assignment_is_valid()
        {
            self.latch_dispatch_failure();
            return false;
        }
        let Some(assignment) = engine.routing_tree_assignment() else {
            self.latch_dispatch_failure();
            return false;
        };
        let Some(context) =
            RoutingTreeWorkerContext::from_engine(engine, &assignment, base_sample_clock)
        else {
            self.latch_invalid_block();
            return false;
        };
        let sequence = self.next_sequence;
        self.next_sequence = self.next_sequence.wrapping_add(1);
        let dispatch_started_at = Instant::now();
        let stamp = WorkStamp {
            quantum_sequence: sequence,
            frames,
            base_sample_clock,
        };
        self.expected_stamp = Some(stamp);
        let Some(mut leases) = self.lease_homes() else {
            self.latch_dispatch_failure();
            return false;
        };
        reassert_routing_tree_bus_assignments(&mut leases, &assignment, context.bus_count);
        if !buses_match_context(&leases, &context) {
            drop(leases);
            self.latch_invalid_block();
            return false;
        }
        let [first, second] = leases;
        let first_sent = self.send_routing_tree_work(0, first, stamp, context);
        let second_sent = self.send_routing_tree_work(1, second, stamp, context);
        #[cfg(any(test, feature = "test-support"))]
        if first_sent && second_sent {
            if let Some(probe) = self.routing_tree_probe.as_ref() {
                probe.record_dispatch(sequence, stamp.base_sample_clock);
            }
        }
        let sent = first_sent && second_sent && self.health.status() == SourceWorkerHealth::Healthy;
        if sent {
            self.set_routing_absolute_deadline(dispatch_started_at, frames);
        }
        sent
    }

    fn send_routing_tree_work(
        &mut self,
        parity: usize,
        mut lease: OwnerLease,
        stamp: WorkStamp,
        context: RoutingTreeWorkerContext,
    ) -> bool {
        let Some(owner) = lease.owner.take() else {
            return false;
        };
        let work = RoutingTreeWork {
            stamp,
            owner,
            context,
        };
        if let Err(error) = self.work_txs[parity].try_send(work) {
            lease.owner = Some(error.into_inner().owner);
            return false;
        }
        self.in_flight_mask |= 1 << parity;
        true
    }

    pub(super) fn collect_routing_tree_output(&mut self, engine: &mut SynthEngine) -> Option<()> {
        let Some(deadline) = self.routing_absolute_deadline.take() else {
            self.latch_completion_failure();
            return None;
        };
        self.collect_routing_tree_output_by(engine, deadline)
    }

    fn collect_routing_tree_output_by(
        &mut self,
        engine: &mut SynthEngine,
        deadline: Instant,
    ) -> Option<()> {
        self.collect_wave(deadline)?;
        let mut leases = self.lease_homes()?;
        for (lease, spare) in leases.iter_mut().zip(&mut self.routing_output_spares) {
            std::mem::swap(&mut lease.owner.as_mut()?.routing_tree.output, spare);
        }
        leases.into_iter().for_each(OwnerLease::return_home);
        self.routing_output_stamp = self.expected_stamp.take();
        engine.observe_worker_utilization(self.load.observe_quantum(self.quantum_busy_ns));
        Some(())
    }

    fn routing_tree_failure_disposition(&mut self) -> SourceWorkerRenderDisposition {
        self.routing_absolute_deadline = None;
        if self.health.status() == SourceWorkerHealth::DeadlineMiss {
            SourceWorkerRenderDisposition::NewlyMissed
        } else {
            SourceWorkerRenderDisposition::Fatal
        }
    }

    #[cfg(any(test, feature = "test-support"))]
    pub fn set_routing_tree_probe_for_test(
        &mut self,
        probe: std::sync::Arc<super::super::source_worker::RoutingTreePipelineProbe>,
    ) {
        self.routing_tree_probe = Some(probe);
    }

    #[cfg(test)]
    pub(crate) fn dispatch_routing_tree_for_test(
        &mut self,
        engine: &SynthEngine,
        frames: usize,
        base_sample_clock: u64,
    ) -> bool {
        self.dispatch_routing_tree(engine, frames, base_sample_clock)
    }
}

/// Whether each bus in use is only with the worker the context gives it to.
fn buses_match_context(leases: &[OwnerLease; 2], context: &RoutingTreeWorkerContext) -> bool {
    leases.iter().enumerate().all(|(parity, lease)| {
        lease.owner.as_ref().is_some_and(|owner| {
            (0..context.bus_count).all(|bus| {
                let is_here = owner.bus_carriers[bus]
                    .as_ref()
                    .is_some_and(|carrier| carrier.owner.is_some());
                is_here == (usize::from(context.bus_worker[bus]) == parity)
            })
        })
    })
}

pub(super) fn reassert_routing_tree_bus_assignments(
    leases: &mut [OwnerLease; 2],
    assignment: &RoutingTreeAssignment,
    bus_count: usize,
) {
    for owner in leases.iter_mut().filter_map(|lease| lease.owner.as_mut()) {
        for (bus, carrier) in owner.bus_carriers.iter_mut().enumerate().take(bus_count) {
            if let Some(chain) = carrier.as_mut().and_then(|carrier| carrier.owner.as_mut()) {
                chain.assigned_worker = assignment.worker_for_bus(bus);
            }
        }
    }
}
