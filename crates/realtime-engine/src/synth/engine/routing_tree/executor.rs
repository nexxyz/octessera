use super::super::super::types::BUS_COUNT;
use super::super::super::voice_pool::{PooledVoice, VoicePool};
#[cfg(feature = "routing-tree-executor")]
use super::super::bus_chain_owner::BusChainOwner;
use super::super::source_worker_load::{
    SOURCE_WORKER_COUNT, SOURCE_WORKER_MAX_COST_UNITS, SOURCE_WORKER_SAMPLE_COST_UNITS,
    SOURCE_WORKER_SYNTH_COST_UNITS,
};
#[cfg(feature = "routing-tree-executor")]
use super::super::SynthEngine;
use super::plan::{RoutingTreePlan, INVALID_COMPONENT_ID, ROUTING_NODE_COUNT};
use crate::synth::types::INSTRUMENT_SLOT_COUNT;

const INVALID_WORKER: u8 = u8::MAX;

#[cfg(test)]
pub(in crate::synth::engine) mod reference;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::synth::engine) struct RoutingTreeAssignment {
    pub(in crate::synth::engine) plan: RoutingTreePlan,
    pub(super) component_worker: [u8; ROUTING_NODE_COUNT],
    pub(super) slot_worker: [u8; INSTRUMENT_SLOT_COUNT],
}

impl RoutingTreeAssignment {
    /// Gives each component, and each slot outside one, to the worker with less projected cost.
    pub(super) fn new(
        plan: RoutingTreePlan,
        synth_counts: [usize; INSTRUMENT_SLOT_COUNT],
        sample_counts: [usize; INSTRUMENT_SLOT_COUNT],
        bus_costs: [u16; BUS_COUNT],
        bus_count: usize,
    ) -> Option<Self> {
        if bus_count > BUS_COUNT || plan.component_count > ROUTING_NODE_COUNT {
            return None;
        }
        let mut assignment = Self {
            plan,
            component_worker: [INVALID_WORKER; ROUTING_NODE_COUNT],
            slot_worker: [INVALID_WORKER; INSTRUMENT_SLOT_COUNT],
        };
        let mut component_cost = [0_u16; ROUTING_NODE_COUNT];
        let slot_cost = |slot: usize| {
            cost_units(synth_counts[slot], SOURCE_WORKER_SYNTH_COST_UNITS)?.checked_add(cost_units(
                sample_counts[slot],
                SOURCE_WORKER_SAMPLE_COST_UNITS,
            )?)
        };
        for slot in 0..INSTRUMENT_SLOT_COUNT {
            let component = plan.slot_component[slot];
            if component == INVALID_COMPONENT_ID {
                continue;
            }
            if usize::from(component) >= plan.component_count {
                return None;
            }
            component_cost[component as usize] =
                component_cost[component as usize].checked_add(slot_cost(slot)?)?;
        }
        for (bus, cost) in bus_costs.iter().copied().take(bus_count).enumerate() {
            let component = plan.bus_component[bus];
            if component == INVALID_COMPONENT_ID || usize::from(component) >= plan.component_count {
                return None;
            }
            component_cost[component as usize] =
                component_cost[component as usize].checked_add(cost)?;
        }
        let mut projected = [0_u16; SOURCE_WORKER_COUNT];
        let mut assigned = [0_usize; SOURCE_WORKER_COUNT];
        for (component, cost) in component_cost
            .iter()
            .copied()
            .take(plan.component_count)
            .enumerate()
        {
            let worker = lighter_worker(projected, assigned);
            assigned[worker] += 1;
            assignment.component_worker[component] = worker as u8;
            projected[worker] = projected[worker].checked_add(cost)?;
        }
        for slot in 0..INSTRUMENT_SLOT_COUNT {
            let component = plan.slot_component[slot];
            if component != INVALID_COMPONENT_ID {
                assignment.slot_worker[slot] = assignment.component_worker[component as usize];
                continue;
            }
            let worker = lighter_worker(projected, assigned);
            assigned[worker] += 1;
            let total = projected[worker].checked_add(slot_cost(slot)?)?;
            if total > SOURCE_WORKER_MAX_COST_UNITS {
                return None;
            }
            projected[worker] = total;
            assignment.slot_worker[slot] = worker as u8;
        }
        Some(assignment)
    }

    #[cfg(feature = "routing-tree-executor")]
    pub(super) fn for_engine(engine: &SynthEngine) -> Option<Self> {
        Self::new(
            RoutingTreePlan::from_render_plan(&engine.render_plan),
            active_counts_by_slot(&engine.synth_voice_pool)?,
            active_counts_by_slot(&engine.sample_voice_pool)?,
            std::array::from_fn(|bus| {
                engine
                    .bus_mix
                    .chains
                    .get(bus)
                    .map(BusChainOwner::cost_units)
                    .unwrap_or(0)
            }),
            engine.bus_mix.chains.len(),
        )
    }

    pub(in crate::synth::engine) fn worker_for_slot(&self, slot: usize) -> Option<usize> {
        let component = self.plan.slot_component.get(slot).copied()?;
        if component != INVALID_COMPONENT_ID {
            return self.worker_for_component(component);
        }
        match self.slot_worker.get(slot).copied()? {
            worker if usize::from(worker) < SOURCE_WORKER_COUNT => Some(usize::from(worker)),
            _ => None,
        }
    }

    pub(in crate::synth::engine) fn worker_for_bus(&self, bus: usize) -> Option<usize> {
        self.plan
            .bus_component
            .get(bus)
            .copied()
            .and_then(|component| self.worker_for_component(component))
    }

    fn worker_for_component(&self, component: u8) -> Option<usize> {
        if component == INVALID_COMPONENT_ID {
            return None;
        }
        let component = usize::from(component);
        if component >= self.plan.component_count {
            return None;
        }
        match self.component_worker.get(component).copied()? {
            worker if usize::from(worker) < SOURCE_WORKER_COUNT => Some(usize::from(worker)),
            _ => None,
        }
    }

    #[cfg(feature = "routing-tree-executor")]
    pub(super) fn has_same_component_worker_mapping(&self, other: &Self) -> bool {
        self.component_worker == other.component_worker && self.slot_worker == other.slot_worker
    }

    #[cfg(feature = "routing-tree-executor")]
    pub(super) fn preserve_component_worker_mapping(&mut self, other: &Self) {
        let mut preserved = [INVALID_WORKER; ROUTING_NODE_COUNT];
        for (next_component, preserved_worker) in preserved
            .iter_mut()
            .enumerate()
            .take(self.plan.component_count)
        {
            let next_mask = self.plan.component_masks[next_component];
            let exact = (0..other.plan.component_count)
                .find(|component| other.plan.component_masks[*component] == next_mask);
            let source = exact.or_else(|| {
                (0..other.plan.component_count)
                    .find(|component| other.plan.component_masks[*component] & next_mask != 0)
            });
            if let Some(source) = source {
                *preserved_worker = other.component_worker[source];
            }
        }
        for (component, preserved_worker) in preserved
            .iter_mut()
            .enumerate()
            .take(self.plan.component_count)
        {
            if *preserved_worker == INVALID_WORKER {
                *preserved_worker = self.component_worker[component];
            }
        }
        self.component_worker = preserved;
        for slot in 0..INSTRUMENT_SLOT_COUNT {
            if self.plan.slot_component[slot] == INVALID_COMPONENT_ID {
                self.slot_worker[slot] = other.slot_worker[slot];
            } else if let Some(worker) = self.worker_for_component(self.plan.slot_component[slot]) {
                self.slot_worker[slot] = worker as u8;
            }
        }
    }
}

// Equal projected cost (an idle engine projects zero everywhere) falls back to
// the worker holding fewer assignments, so an idle start still uses both.
fn lighter_worker(
    projected: [u16; SOURCE_WORKER_COUNT],
    assigned: [usize; SOURCE_WORKER_COUNT],
) -> usize {
    match projected[1].cmp(&projected[0]) {
        std::cmp::Ordering::Less => 1,
        std::cmp::Ordering::Greater => 0,
        std::cmp::Ordering::Equal => usize::from(assigned[1] < assigned[0]),
    }
}

fn cost_units(count: usize, unit: u16) -> Option<u16> {
    count
        .checked_mul(usize::from(unit))
        .and_then(|cost| u16::try_from(cost).ok())
}

fn active_counts_by_slot<V: PooledVoice, const LANES: usize>(
    pool: &VoicePool<V, LANES>,
) -> Option<[usize; INSTRUMENT_SLOT_COUNT]> {
    let mut counts = [0; INSTRUMENT_SLOT_COUNT];
    for (slot, count) in counts.iter_mut().enumerate() {
        *count = pool.active_count_for_slot(slot)?;
    }
    Some(counts)
}
