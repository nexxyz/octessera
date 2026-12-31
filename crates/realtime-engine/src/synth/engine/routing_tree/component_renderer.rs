use super::super::bus_chain_owner::BusChainCarrier;
use super::super::mix_stage::{stage_mix_block, MixStageBlock, MixStageBus, MixStageContext};
use super::worker::{RoutingTreeOwnerData, RoutingTreeWorkerContext};
use crate::synth::tempo_clock::Beat;
use crate::synth::types::BUS_COUNT;
use crate::synth::voice_pool::PooledVoice;

pub(super) fn stage_components(
    worker: u8,
    bus_carriers: &mut [Option<BusChainCarrier>; BUS_COUNT],
    routing: &mut RoutingTreeOwnerData,
    context: &RoutingTreeWorkerContext,
    frames: usize,
    tempo: Beat,
) -> Result<(), ()> {
    let mut buses: [Option<MixStageBus<'_>>; BUS_COUNT] = std::array::from_fn(|_| None);
    for (bus, carrier) in bus_carriers.iter_mut().enumerate().take(context.bus_count) {
        if context.bus_worker[bus] != worker {
            continue;
        }
        let Some(carrier) = carrier.as_mut() else {
            return Err(());
        };
        let Some(chain) = carrier.owner.as_mut() else {
            continue;
        };
        buses[bus] = Some(MixStageBus {
            chain,
            scratch: &mut carrier.scratch,
            spread: &mut carrier.routing_tree_spread_state,
        });
    }
    for frame in 0..frames {
        routing.output.source_active[frame] =
            routing.scratch.preview_active[frame] || frame < routing.scratch.source.rendered_prefix;
    }
    stage_mix_block(
        &MixStageContext {
            worker,
            slot_worker: &context.slot_worker,
            bus_worker: &context.bus_worker,
            slot_route: &context.slot_route,
            slot_volume: &context.slot_volume,
            slot_pan_gains: &context.slot_pan_gains,
            bus_volume: &context.bus_volume,
            bus_pan_gains: &context.bus_pan_gains,
            ramps: &context.mixer_gain_ramps,
            bus_count: context.bus_count,
            sample_rate: context.sample_rate,
            bus_idle_threshold: context.bus_idle_threshold,
            fx_activity_hold_frames: context.fx_activity_hold_frames,
            signals: context.signals,
            measures_peaks: context.measures_peaks,
            signal_tap: context.signal_tap,
            tempo,
        },
        MixStageBlock {
            frames,
            slot_out: &routing.scratch.slot_out,
            preview_out: &routing.scratch.preview_out,
            bus_input: &mut routing.scratch.bus_input,
            momentary_fx: &mut routing.momentary_fx,
            retired_momentary_fx: &mut routing.retired_momentary_fx,
            left: &mut routing.output.left,
            right: &mut routing.output.right,
            source_active: &mut routing.output.source_active,
            bus_active: &mut routing.output.bus_active,
        },
        &mut buses,
    )?;
    let bank = &routing.source_bank;
    routing.output.active_synth_voices = bank.synth.iter().filter(|voice| voice.active).count();
    routing.output.active_sample_voices = bank.sample.iter().filter(|voice| voice.active).count();
    routing.output.sounding_voices = bank
        .synth
        .iter()
        .filter(|voice| is_sounding(*voice))
        .count()
        + bank
            .sample
            .iter()
            .filter(|voice| is_sounding(*voice))
            .count();
    routing.output.active_preview_sample_voices = routing
        .preview_sample_voices
        .iter()
        .filter(|voice| voice.is_some())
        .count();
    routing.output.active_momentary_fx = routing.momentary_fx.len();
    routing.output.active_bus_fx_slots = bus_carriers
        .iter()
        .filter_map(|carrier| carrier.as_ref().and_then(|carrier| carrier.owner.as_ref()))
        .map(|chain| chain.active_slot_count)
        .sum();
    Ok(())
}

fn is_sounding(voice: &impl PooledVoice) -> bool {
    voice.is_active() && !voice.declick().is_fading()
}
