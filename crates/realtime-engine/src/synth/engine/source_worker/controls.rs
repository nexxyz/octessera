use super::super::SynthEngine;
use super::carrier_transfer::with_owner_state_home;
use super::lease::OwnerLease;
use super::SourceWorkerRuntime;

impl SourceWorkerRuntime {
    pub fn with_controls_ready<R>(
        &mut self,
        engine: &mut SynthEngine,
        apply: impl FnOnce(&mut SynthEngine) -> R,
    ) -> Option<R> {
        self.with_routing_tree_controls_ready(engine, engine.sample_clock, |engine| {
            Ok(apply(engine))
        })
    }

    /// Looks at the owners' state on the engine even after a failure ended the workers' health.
    pub(crate) fn with_recovered_routing_tree_owners<R>(
        &mut self,
        engine: &mut SynthEngine,
        inspect: impl FnOnce(&SynthEngine) -> R,
    ) -> Option<R> {
        self.accept_available_completions();
        let mut leases = self.lease_homes()?;
        let result = with_owner_state_home(engine, &mut leases, |engine| Ok(inspect(engine)))?;
        leases.into_iter().for_each(OwnerLease::return_home);
        Some(result)
    }
}
