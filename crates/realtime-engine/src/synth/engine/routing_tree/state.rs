use super::super::super::types::{
    MomentaryFxTarget, SAMPLE_VOICE_LANE_CAPACITY, SYNTH_VOICE_LANE_CAPACITY,
};
use super::super::retired_state::{store_retired_momentary, store_retired_preview};
use super::super::SynthEngine;
use super::executor::RoutingTreeAssignment;
use super::source_bank::RoutingTreeSourceBank;
use super::worker::RoutingTreeOwnerData;

/// Moves the owners' voices and Play FX home; an owner state that does not fit stays where it is.
pub(in crate::synth::engine) fn move_owner_state_to_engine(
    engine: &mut SynthEngine,
    first: &mut RoutingTreeOwnerData,
    second: &mut RoutingTreeOwnerData,
) -> bool {
    let Some(assignment) = engine.routing_tree_assignment() else {
        return false;
    };
    if !owner_states_fit_engine(engine, &assignment, first, second) {
        return false;
    }
    transfer_owner_retirements(engine, first, second);
    if !first.source_bank.merge_from(
        &mut second.source_bank,
        &mut engine.pending_render_retired.sample_voices,
    ) || !install_source_bank(engine, &mut first.source_bank)
    {
        return false;
    }
    std::mem::swap(
        &mut engine.preview_sample_voices,
        &mut first.preview_sample_voices,
    );
    first.momentary_fx.append(&mut engine.momentary_fx);
    std::mem::swap(&mut first.momentary_fx, &mut engine.momentary_fx);
    engine.momentary_fx.append(&mut second.momentary_fx);
    true
}

/// Gives each owner the voices and Play FX its worker renders; the first plays the previews.
pub(in crate::synth::engine) fn move_engine_state_to_owners(
    engine: &mut SynthEngine,
    assignment: &RoutingTreeAssignment,
    first: &mut RoutingTreeOwnerData,
    second: &mut RoutingTreeOwnerData,
) -> bool {
    if !engine_state_fits_owners(engine, assignment, first, second)
        || !take_into_bank(engine, &mut first.source_bank)
        || !first
            .source_bank
            .reassign_to(&mut second.source_bank, assignment)
    {
        return false;
    }
    std::mem::swap(
        &mut engine.preview_sample_voices,
        &mut first.preview_sample_voices,
    );
    let mut index = 0;
    while index < engine.momentary_fx.len() {
        let owner = match momentary_worker(assignment, engine.momentary_fx[index].target) {
            Some(0) => &mut *first,
            Some(_) => &mut *second,
            None => {
                index += 1;
                continue;
            }
        };
        owner.momentary_fx.push(engine.momentary_fx.remove(index));
    }
    true
}

/// Moves the home voices into the empty `bank`.
fn take_into_bank(engine: &mut SynthEngine, bank: &mut RoutingTreeSourceBank) -> bool {
    engine.synth_voice_pool.take_routing_bank_into(
        &mut engine.synth_voice_rings,
        &mut bank.synth,
        &mut bank.rings,
    ) && engine.sample_voice_pool.take_lanes_into(&mut bank.sample)
}

fn install_source_bank(engine: &mut SynthEngine, bank: &mut RoutingTreeSourceBank) -> bool {
    engine.synth_voice_pool.install_routing_bank(
        &mut engine.synth_voice_rings,
        &mut bank.synth,
        &mut bank.rings,
    ) && engine
        .sample_voice_pool
        .install_lanes_from(&mut bank.sample)
}

/// The worker that runs a Play FX; none for one on the master, which stays with the engine.
fn momentary_worker(
    assignment: &RoutingTreeAssignment,
    target: MomentaryFxTarget,
) -> Option<usize> {
    match target {
        MomentaryFxTarget::Instrument { index } => assignment.worker_for_slot(index),
        MomentaryFxTarget::FxBus { index } => assignment.worker_for_bus(index),
        MomentaryFxTarget::Global => None,
    }
}

fn owner_states_fit_engine(
    engine: &SynthEngine,
    assignment: &RoutingTreeAssignment,
    first: &RoutingTreeOwnerData,
    second: &RoutingTreeOwnerData,
) -> bool {
    !engine.synth_voice_pool.has_home()
        && !engine.sample_voice_pool.has_home()
        && engine.preview_sample_voices.iter().all(Option::is_none)
        && second.preview_sample_voices.iter().all(Option::is_none)
        && owner_state_matches(first, 0, assignment)
        && owner_state_matches(second, 1, assignment)
        && retirement_capacity_available(engine, first, second)
}

fn owner_state_matches(
    owner: &RoutingTreeOwnerData,
    parity: usize,
    assignment: &RoutingTreeAssignment,
) -> bool {
    owner
        .source_bank
        .active_slots()
        .all(|slot| assignment.worker_for_slot(slot) == Some(parity))
        && owner
            .momentary_fx
            .iter()
            .all(|state| momentary_worker(assignment, state.target) == Some(parity))
}

fn engine_state_fits_owners(
    engine: &SynthEngine,
    assignment: &RoutingTreeAssignment,
    first: &RoutingTreeOwnerData,
    second: &RoutingTreeOwnerData,
) -> bool {
    engine.synth_voice_pool.has_home()
        && engine.sample_voice_pool.has_home()
        && first.source_bank.active_slots().next().is_none()
        && second.source_bank.active_slots().next().is_none()
        && first.preview_sample_voices.iter().all(Option::is_none)
        && engine_voice_slots(engine).all(|slot| assignment.worker_for_slot(slot).is_some())
        && engine.momentary_fx.iter().all(|state| {
            state.target == MomentaryFxTarget::Global
                || momentary_worker(assignment, state.target).is_some()
        })
}

fn engine_voice_slots(engine: &SynthEngine) -> impl Iterator<Item = usize> + '_ {
    let synth = (0..SYNTH_VOICE_LANE_CAPACITY)
        .filter_map(|lane| engine.synth_voice_pool.lane(lane))
        .filter(|voice| voice.active)
        .map(|voice| voice.instrument_slot as usize);
    let sample = (0..SAMPLE_VOICE_LANE_CAPACITY)
        .filter_map(|lane| engine.sample_voice_pool.lane(lane))
        .filter(|voice| voice.active)
        .map(|voice| voice.instrument_slot as usize);
    synth.chain(sample)
}

fn retirement_capacity_available(
    engine: &SynthEngine,
    first: &RoutingTreeOwnerData,
    second: &RoutingTreeOwnerData,
) -> bool {
    let preview_count = first.retired_preview_samples.iter().flatten().count()
        + second.retired_preview_samples.iter().flatten().count();
    let momentary_count = first.retired_momentary_fx.iter().flatten().count()
        + second.retired_momentary_fx.iter().flatten().count();
    preview_count
        <= engine
            .pending_render_retired
            .preview_sample_voices
            .iter()
            .filter(|slot| slot.is_none())
            .count()
        && momentary_count
            <= engine
                .pending_render_retired
                .displaced_momentary_fx
                .iter()
                .filter(|slot| slot.is_none())
                .count()
}

fn transfer_owner_retirements(
    engine: &mut SynthEngine,
    first: &mut RoutingTreeOwnerData,
    second: &mut RoutingTreeOwnerData,
) {
    for owner in [first, second] {
        for voice in owner
            .retired_preview_samples
            .iter_mut()
            .filter_map(Option::take)
        {
            store_retired_preview(
                &mut engine.pending_render_retired.preview_sample_voices,
                voice,
            );
        }
        for state in owner
            .retired_momentary_fx
            .iter_mut()
            .filter_map(Option::take)
        {
            store_retired_momentary(
                &mut engine.pending_render_retired.displaced_momentary_fx,
                state,
            );
        }
    }
}
