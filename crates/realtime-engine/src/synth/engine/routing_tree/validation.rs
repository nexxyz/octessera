use super::super::super::fx_param::ranged_fx_kind;
use super::super::super::fx_params::FxSource;
use super::super::super::types::{BUS_COUNT, BUS_SLOTS_PER_BUS, INSTRUMENT_SLOT_COUNT};
use super::super::render_plan::RenderPlanRoute;
use super::super::SynthEngine;
use super::plan::{RoutingTreePlan, INVALID_COMPONENT_ID, ROUTING_NODE_COUNT};

pub(super) fn valid_render_plan(engine: &SynthEngine, plan: &RoutingTreePlan) -> bool {
    let expected = RoutingTreePlan::from_render_plan(&engine.render_plan);
    if plan.generation != expected.generation
        || !plan.same_structure(&expected)
        || plan.component_count > ROUTING_NODE_COUNT
        || engine.bus_mix.chains.len() > BUS_COUNT
        || engine.render_plan.bus_fx_slots.len() != engine.bus_mix.chains.len()
        || engine.bus_mix.pan_pos.len() != engine.bus_mix.chains.len()
        || engine.bus_mix.pan_gains.len() != engine.bus_mix.chains.len()
        || engine.bus_mix.volume.len() != engine.bus_mix.chains.len()
        || engine.bus_mix.output_spread_state.len() != engine.bus_mix.chains.len()
    {
        return false;
    }
    if !valid_components(plan) {
        return false;
    }
    for slot in 0..INSTRUMENT_SLOT_COUNT {
        let topology = engine.render_plan.instrument_slots[slot];
        if topology.kind != engine.slot_kind[slot] {
            return false;
        }
        match (topology.route, engine.slot_route[slot]) {
            (RenderPlanRoute::Direct, 0) => {}
            (RenderPlanRoute::Bus(bus), route)
                if route == bus + 1 && bus < engine.bus_mix.chains.len() => {}
            _ => return false,
        }
    }
    for bus in 0..engine.bus_mix.chains.len() {
        let owner = &engine.bus_mix.chains[bus];
        if owner.logical_bus_id != bus {
            return false;
        }
        for slot in 0..BUS_SLOTS_PER_BUS {
            let plan_slot = engine.render_plan.bus_fx_slots[bus][slot];
            let params = &owner.slot_params[slot];
            let source = params.source().map(|(source, _)| source);
            if plan_slot.kind != ranged_fx_kind(params)
                || plan_slot.source != source
                || source
                    .is_some_and(|source| !valid_fx_source(source, engine.bus_mix.chains.len()))
            {
                return false;
            }
        }
    }
    true
}

fn valid_components(plan: &RoutingTreePlan) -> bool {
    for component in 0..plan.component_count {
        if plan.component_masks[component] == 0 {
            return false;
        }
    }
    if plan.component_masks[plan.component_count..]
        .iter()
        .any(|mask| *mask != 0)
    {
        return false;
    }
    for node in 0..ROUTING_NODE_COUNT {
        let component = if node < INSTRUMENT_SLOT_COUNT {
            plan.slot_component[node]
        } else {
            plan.bus_component[node - INSTRUMENT_SLOT_COUNT]
        };
        let in_mask = plan
            .component_masks
            .iter()
            .any(|mask| *mask & (1_u16 << node) != 0);
        if component == INVALID_COMPONENT_ID {
            if in_mask {
                return false;
            }
        } else if component as usize >= plan.component_count
            || plan.component_masks[component as usize] & (1_u16 << node) == 0
        {
            return false;
        }
    }
    true
}

fn valid_fx_source(source: FxSource, bus_count: usize) -> bool {
    match source {
        FxSource::Instrument(index) => index < INSTRUMENT_SLOT_COUNT,
        FxSource::Bus(index) => index < bus_count,
    }
}
