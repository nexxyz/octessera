use super::SynthEngine;

/// The lane a new voice of `slot` goes to, or `None` when the source workers have no room for
/// it; a refusal is recorded. Without worker placement the victim or first free lane is used.
pub(super) fn admission_lane(
    engine: &mut SynthEngine,
    slot: usize,
    cost_units: u16,
    victim_lane: Option<usize>,
    first_inactive_lane: Option<usize>,
    inactive_lanes: impl FnOnce(&SynthEngine) -> [Option<usize>; 2],
) -> Option<usize> {
    #[cfg(feature = "routing-tree-executor")]
    let routing_control = engine.routing_tree_assignment.is_some()
        && engine.routing_tree_source_event_sample_clock.is_some();
    #[cfg(not(feature = "routing-tree-executor"))]
    let routing_control = false;
    if routing_control || engine.source_worker_load.is_none() {
        return Some(victim_lane.or(first_inactive_lane).unwrap_or(0));
    }
    let required_worker = worker_for_slot(engine, slot);
    let inactive_lanes = inactive_lanes(engine);
    let lane = if let Some(worker) = required_worker {
        choose_lane_for_worker(worker, victim_lane, inactive_lanes)
    } else {
        choose_lane(engine, cost_units, victim_lane, inactive_lanes)
    };
    if lane.is_none() {
        #[cfg(feature = "routing-tree-executor")]
        if required_worker.is_some() && first_inactive_lane.is_some() {
            engine.reject_routing_tree_mutation_for_control();
        } else {
            engine.record_voice_admission_drop();
        }
        #[cfg(not(feature = "routing-tree-executor"))]
        engine.record_voice_admission_drop();
    }
    lane
}

fn worker_for_slot(engine: &SynthEngine, slot: usize) -> Option<usize> {
    #[cfg(feature = "routing-tree-executor")]
    if let Some(assignment) = engine.routing_tree_assignment.as_ref() {
        return assignment.worker_for_slot(slot);
    }
    let _ = (engine, slot);
    None
}

fn choose_lane(
    engine: &SynthEngine,
    new_cost_units: u16,
    victim_lane: Option<usize>,
    inactive_lanes: [Option<usize>; 2],
) -> Option<usize> {
    let load = engine.source_worker_load.as_ref()?;
    let victim = victim_lane.map(|lane| (lane % 2, new_cost_units));
    let selected_worker = load.choose_worker(
        engine.source_worker_active_cost_units(),
        new_cost_units,
        victim,
        [inactive_lanes[0].is_some(), inactive_lanes[1].is_some()],
    )?;
    if victim_lane.is_some_and(|lane| lane % 2 == selected_worker) {
        victim_lane
    } else {
        inactive_lanes[selected_worker]
    }
}

fn choose_lane_for_worker(
    required_worker: usize,
    victim_lane: Option<usize>,
    inactive_lanes: [Option<usize>; 2],
) -> Option<usize> {
    if required_worker >= 2 {
        return None;
    }
    if let Some(victim_lane) = victim_lane {
        return (victim_lane % 2 == required_worker).then_some(victim_lane);
    }
    inactive_lanes[required_worker]
}
