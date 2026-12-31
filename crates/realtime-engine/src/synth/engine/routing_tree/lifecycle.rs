use super::super::bus_chain_owner::BusChainCarrier;
use super::super::source_worker::carrier_transfer::hand_out_engine_state;
use super::super::source_worker::lifecycle::{OwnerEnvelope, SourceWorkerLifecycle};
use super::super::source_worker_protocol::{SourceWorkerSetupError, SourceWorkerStartHook};
use super::super::{SourceWorkerRuntime, SynthEngine};
use super::worker::RoutingTreeOwnerData;

impl SourceWorkerLifecycle {
    pub fn start_routing_tree_prewarmed(
        engine: &mut SynthEngine,
        active_frames: usize,
    ) -> Result<(SourceWorkerLifecycle, SourceWorkerRuntime), SourceWorkerSetupError> {
        start_prewarmed(engine, active_frames, None)
    }

    pub fn start_routing_tree_prewarmed_with_hook(
        engine: &mut SynthEngine,
        active_frames: usize,
        start_hook: SourceWorkerStartHook,
    ) -> Result<(SourceWorkerLifecycle, SourceWorkerRuntime), SourceWorkerSetupError> {
        start_prewarmed(engine, active_frames, Some(start_hook))
    }
}

/// The engine is of no more use once this fails: its voices may already be with the workers.
fn start_prewarmed(
    engine: &mut SynthEngine,
    active_frames: usize,
    start_hook: Option<SourceWorkerStartHook>,
) -> Result<(SourceWorkerLifecycle, SourceWorkerRuntime), SourceWorkerSetupError> {
    if !engine.enable_routing_tree() {
        return Err(SourceWorkerSetupError::RoutingTreeAdmissionUnavailable);
    }
    let (lifecycle, mut runtime) =
        SourceWorkerLifecycle::start(start_hook, engine.sample_rate, active_frames)?;
    let primed = move_engine_to_owners(engine).is_some_and(|owners| {
        runtime.seed_home(owners);
        runtime.prime_routing_tree(engine, active_frames)
    });
    if !primed {
        drop(runtime);
        lifecycle.shutdown();
        return Err(SourceWorkerSetupError::RoutingTreeAdmissionUnavailable);
    }
    Ok((lifecycle, runtime))
}

fn move_engine_to_owners(engine: &mut SynthEngine) -> Option<[OwnerEnvelope; 2]> {
    engine.block_slot_scratch.inline_source_executor = None;
    let mut owners = [0, 1].map(|parity| OwnerEnvelope {
        parity,
        bus_carriers: std::array::from_fn(|bus| {
            (bus % 2 == parity).then(|| BusChainCarrier::new(bus, engine.sample_rate))
        }),
        routing_tree: RoutingTreeOwnerData::new(engine),
    });
    let [first, second] = &mut owners;
    hand_out_engine_state(engine, first, second)?;
    Some(owners)
}
