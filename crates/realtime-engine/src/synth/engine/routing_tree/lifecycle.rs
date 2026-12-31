use super::super::bus_chain_owner::BusChainCarrier;
use super::super::render_routing::FxBusOutputSpreadState;
use super::super::source_worker::lifecycle::{OwnerEnvelope, SourceWorkerLifecycle};
use super::super::source_worker_protocol::{SourceWorkerSetupError, SourceWorkerStartHook};
use super::super::{SourceWorkerRuntime, SynthEngine};
use super::state;
use super::worker::RoutingTreeOwnerData;
use crate::synth::types::BUS_COUNT;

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
    let assignment = engine.routing_tree_assignment()?;
    engine.block_slot_scratch.inline_source_executor = None;
    let mut owners = [0, 1].map(|parity| OwnerEnvelope {
        parity,
        bus_carriers: std::array::from_fn(|_| None),
        routing_tree: Some(RoutingTreeOwnerData::new(engine)),
    });
    for bus in 0..BUS_COUNT {
        let mut carrier = BusChainCarrier::new(bus, None);
        carrier.routing_tree_spread_state = Some(FxBusOutputSpreadState::new(engine.sample_rate));
        let worker = assignment.worker_for_bus(bus).unwrap_or(bus % 2);
        owners[worker].bus_carriers[bus] = Some(carrier);
    }
    for chain in engine.bus_mix.chains.drain(..) {
        let bus = chain.logical_bus_id;
        let worker = assignment.worker_for_bus(bus).unwrap_or(bus % 2);
        owners[worker].bus_carriers[bus].as_mut()?.owner = Some(chain);
    }
    let [first, second] = &mut owners;
    state::move_engine_state_to_owners(
        engine,
        &assignment,
        first.routing_tree.as_mut()?,
        second.routing_tree.as_mut()?,
    )
    .then_some(owners)
}
