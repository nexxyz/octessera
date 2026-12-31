use super::super::source_worker_health::SourceWorkerHealth;
use super::super::SynthEngine;
use super::carrier_transfer::with_owner_state_home;
use super::lease::OwnerLease;
use super::routing_tree_pipeline::reassert_routing_tree_bus_assignments;
use super::SourceWorkerRuntime;

impl SourceWorkerRuntime {
    pub(in crate::synth::engine) fn with_routing_tree_controls_ready<R>(
        &mut self,
        engine: &mut SynthEngine,
        effective_sample_clock: u64,
        apply: impl FnOnce(&mut SynthEngine) -> Result<R, ()>,
    ) -> Option<R> {
        if self.expected_stamp.is_some()
            || !self.home_is_ready()
            || self.health.status() != SourceWorkerHealth::Healthy
        {
            return None;
        }
        let assignment = engine.routing_tree_assignment()?;
        let mut leases = self.lease_homes()?;
        reassert_routing_tree_bus_assignments(
            &mut leases,
            &assignment,
            engine.bus_mix.pan_pos.len(),
        );
        let result = with_owner_state_home(engine, &mut leases, |engine| {
            engine.with_routing_tree_source_event_sample_clock(effective_sample_clock, apply)
        })?;
        leases.into_iter().for_each(OwnerLease::return_home);
        Some(result)
    }
}
