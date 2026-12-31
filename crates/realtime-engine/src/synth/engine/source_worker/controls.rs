use super::super::SynthEngine;
use super::carrier_transfer;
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

    pub fn with_recovered_owners<R>(
        &mut self,
        engine: &mut SynthEngine,
        inspect: impl FnOnce(&SynthEngine) -> R,
    ) -> Option<R> {
        self.with_routing_tree_controls_ready(engine, engine.sample_clock, |engine| {
            Ok(inspect(engine))
        })
    }

    pub(crate) fn with_recovered_routing_tree_owners<R>(
        &mut self,
        engine: &mut SynthEngine,
        inspect: impl FnOnce(&SynthEngine) -> R,
    ) -> Option<R> {
        self.reclaim_available(engine);
        if !self.home_is_ready() {
            return None;
        }
        let mut first = self.lease_home(0)?;
        let Some(mut second) = self.lease_home(1) else {
            first.return_fault();
            return None;
        };
        let result = carrier_transfer::with_both_source_owners_for_routing_tree_controls(
            engine,
            &mut first,
            &mut second,
            |engine, _| Ok(inspect(engine)),
        );
        match result {
            Ok(result) => {
                first.return_home();
                second.return_home();
                Some(result)
            }
            Err(()) => None,
        }
    }
}
