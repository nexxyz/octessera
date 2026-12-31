use super::super::super::types::BUS_COUNT;
use super::super::bus_chain_owner::BusChainCarrier;
use super::super::routing_tree::state;
use super::super::SynthEngine;
use super::lease::OwnerLease;
use super::lifecycle::OwnerEnvelope;

/// Gives the engine everything the two owners hold while `operation` runs, then hands it back
/// out by the assignment the operation left.
pub(super) fn with_owner_state_home<R>(
    engine: &mut SynthEngine,
    leases: &mut [OwnerLease; 2],
    operation: impl FnOnce(&mut SynthEngine) -> Result<R, ()>,
) -> Option<R> {
    let [Some(first), Some(second)] = leases.each_mut().map(|lease| lease.owner.as_mut()) else {
        return None;
    };
    if !engine.bus_mix.chains.is_empty()
        || !buses_match_workers(first, second, engine.bus_mix.pan_pos.len())
        || !state::move_owner_state_to_engine(
            engine,
            &mut first.routing_tree,
            &mut second.routing_tree,
        )
    {
        return None;
    }
    for bus in 0..BUS_COUNT {
        let carrier = first.bus_carriers[bus]
            .as_mut()
            .or(second.bus_carriers[bus].as_mut())?;
        if let Some(chain) = carrier.owner.take() {
            engine.bus_mix.chains.push(chain);
        }
    }
    swap_spread_states(engine, first, second);
    let result = operation(engine);
    swap_spread_states(engine, first, second);
    hand_out_engine_state(engine, first, second)?;
    result.ok()
}

/// Moves the engine's voices, Play FX and bus chains to the worker each belongs to.
pub(in crate::synth::engine) fn hand_out_engine_state(
    engine: &mut SynthEngine,
    first: &mut OwnerEnvelope,
    second: &mut OwnerEnvelope,
) -> Option<()> {
    let assignment = engine.routing_tree_assignment()?;
    let chains = &engine.bus_mix.chains;
    if chains.len() > BUS_COUNT
        || chains
            .iter()
            .enumerate()
            .any(|(bus, chain)| chain.logical_bus_id != bus)
        || !state::move_engine_state_to_owners(
            engine,
            &assignment,
            &mut first.routing_tree,
            &mut second.routing_tree,
        )
    {
        return None;
    }
    let mut chains = engine.bus_mix.chains.drain(..);
    for bus in 0..BUS_COUNT {
        let mut carrier = first.bus_carriers[bus]
            .take()
            .or_else(|| second.bus_carriers[bus].take())?;
        carrier.owner = chains.next();
        let worker = bus_worker(&carrier, bus);
        let owner = if worker == first.parity {
            &mut *first
        } else {
            &mut *second
        };
        owner.bus_carriers[bus] = Some(carrier);
    }
    Some(())
}

/// Whether every bus is with exactly one owner, the one whose worker runs it, and has its chain
/// if it is one of the `bus_count` in use.
fn buses_match_workers(first: &OwnerEnvelope, second: &OwnerEnvelope, bus_count: usize) -> bool {
    bus_count <= BUS_COUNT
        && (0..BUS_COUNT).all(|bus| {
            let (carrier, parity) = match (&first.bus_carriers[bus], &second.bus_carriers[bus]) {
                (Some(carrier), None) => (carrier, first.parity),
                (None, Some(carrier)) => (carrier, second.parity),
                _ => return false,
            };
            carrier.logical_bus_id == bus
                && carrier.owner.is_some() == (bus < bus_count)
                && bus_worker(carrier, bus) == parity
        })
}

/// A bus without FX has no worker of its own and alternates between the two.
fn bus_worker(carrier: &BusChainCarrier, bus: usize) -> usize {
    carrier
        .owner
        .as_ref()
        .and_then(|chain| chain.assigned_worker)
        .unwrap_or(bus % 2)
}

fn swap_spread_states(
    engine: &mut SynthEngine,
    first: &mut OwnerEnvelope,
    second: &mut OwnerEnvelope,
) {
    let carriers = first
        .bus_carriers
        .iter_mut()
        .zip(&mut second.bus_carriers)
        .filter_map(|(first, second)| first.as_mut().or(second.as_mut()));
    for (carrier, state) in carriers.zip(&mut engine.bus_mix.output_spread_state) {
        std::mem::swap(&mut carrier.routing_tree_spread_state, state);
    }
}
