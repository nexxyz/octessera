use super::super::dsp_config::BusIdleThreshold;
use super::super::fx_params::{FxSource, FxSourceTap};
use super::super::signal_tap::{SignalSet, SignalSource, SignalTap};
use super::super::tempo_clock::Beat;
use super::super::types::{MomentaryFxTarget, BUS_COUNT, BUS_SLOTS_PER_BUS, INSTRUMENT_SLOT_COUNT};
use super::bus_chain_owner::{BusChainBlockScratch, BusChainFrameOutput, BusChainOwner};
use super::control::MOMENTARY_FX_CAPACITY;
use super::fx_source::resolve_fx_source;
use super::mixer_gain_ramp::MixerGainRamps;
use super::momentary_fx_state::MomentaryFxState;
use super::render_momentary_fx::process_momentary_fx_states;
use super::render_plan::RenderPlanRoute;
use super::render_routing::{render_bus_stereo_output, FxBusOutputSpreadState};

/// What one mix pass reads: the mixer settings and which instruments and buses this pass owns.
/// The inline path owns everything as worker 0; a routing-tree worker owns its half.
pub(super) struct MixStageContext<'a> {
    pub(super) worker: u8,
    pub(super) slot_worker: &'a [u8; INSTRUMENT_SLOT_COUNT],
    pub(super) bus_worker: &'a [u8; BUS_COUNT],
    pub(super) slot_route: &'a [RenderPlanRoute; INSTRUMENT_SLOT_COUNT],
    pub(super) slot_volume: &'a [f32; INSTRUMENT_SLOT_COUNT],
    pub(super) slot_pan_gains: &'a [(f32, f32); INSTRUMENT_SLOT_COUNT],
    pub(super) bus_volume: &'a [f32],
    pub(super) bus_pan_gains: &'a [(f32, f32)],
    pub(super) ramps: &'a MixerGainRamps,
    pub(super) bus_count: usize,
    pub(super) sample_rate: u32,
    pub(super) bus_idle_threshold: BusIdleThreshold,
    pub(super) fx_activity_hold_frames: u32,
    pub(super) signals: SignalSet,
    pub(super) measures_peaks: bool,
    pub(super) signal_tap: &'static SignalTap,
    /// The tempo clock at the block's first frame.
    pub(super) tempo: Beat,
}

/// One block's rendered sources and where the pass mixes them. `left`, `right` and `bus_active`
/// start silent; `source_active` already holds the sources' own activity.
pub(super) struct MixStageBlock<'a> {
    pub(super) frames: usize,
    pub(super) slot_out: &'a [Vec<f32>; INSTRUMENT_SLOT_COUNT],
    pub(super) preview_out: &'a [f32],
    pub(super) bus_input: &'a mut [Vec<f32>; BUS_COUNT],
    pub(super) momentary_fx: &'a mut Vec<MomentaryFxState>,
    pub(super) retired_momentary_fx: &'a mut [Option<MomentaryFxState>; MOMENTARY_FX_CAPACITY],
    pub(super) left: &'a mut [f32],
    pub(super) right: &'a mut [f32],
    pub(super) source_active: &'a mut [bool],
    pub(super) bus_active: &'a mut [bool],
}

/// A bus this pass runs: its chain, block scratch and output spread.
pub(super) struct MixStageBus<'a> {
    pub(super) chain: &'a mut BusChainOwner,
    pub(super) scratch: &'a mut BusChainBlockScratch,
    pub(super) spread: &'a mut FxBusOutputSpreadState,
}

/// The Play FX states a pass runs and where finished ones retire.
struct MomentaryFxBank<'a> {
    states: &'a mut Vec<MomentaryFxState>,
    retired: &'a mut [Option<MomentaryFxState>; MOMENTARY_FX_CAPACITY],
}

/// Where a pass adds its stereo output and activity.
struct MixStageOutput<'a> {
    left: &'a mut [f32],
    right: &'a mut [f32],
    source_active: &'a mut [bool],
    bus_active: &'a mut [bool],
}

/// Mixes one block: per frame the owned instruments in slot order go direct or into their bus,
/// then the preview; then each owned bus runs its chain over the block and adds its stereo
/// output, with the block's largest Delay spread. Returns the executed bus chain cost.
pub(super) fn stage_mix_block(
    context: &MixStageContext<'_>,
    block: MixStageBlock<'_>,
    buses: &mut [Option<MixStageBus<'_>>; BUS_COUNT],
) -> Result<u16, ()> {
    let MixStageBlock {
        frames,
        slot_out,
        preview_out,
        bus_input,
        momentary_fx,
        retired_momentary_fx,
        left,
        right,
        source_active,
        bus_active,
    } = block;
    let mut momentary = MomentaryFxBank {
        states: momentary_fx,
        retired: retired_momentary_fx,
    };
    let mut output = MixStageOutput {
        left,
        right,
        source_active,
        bus_active,
    };
    let worker = context.worker;
    let ramps = context.ramps;
    let ramping = ramps.mix_active();
    let any_momentary = !momentary.states.is_empty();
    for fx in momentary
        .states
        .iter_mut()
        .filter(|fx| fx.target != MomentaryFxTarget::Global)
    {
        fx.voice.follow_tempo(context.tempo.bpm);
    }
    let fx_sources = bus_fx_sources(context, buses)?;
    let any_source = fx_sources.iter().flatten().any(Option::is_some);
    let mut slot_peaks = [0.0_f32; INSTRUMENT_SLOT_COUNT];
    for frame in 0..frames {
        let ramped_slot_gains;
        let (slot_volume, slot_pan_gains) = if ramping {
            ramped_slot_gains =
                ramps.slot_gains_at(frame as u32, context.slot_volume, context.slot_pan_gains);
            (&ramped_slot_gains.0, &ramped_slot_gains.1)
        } else {
            (context.slot_volume, context.slot_pan_gains)
        };
        let mut raw_slots = [0.0_f32; INSTRUMENT_SLOT_COUNT];
        let mut local_active = false;
        for (slot, raw) in raw_slots.iter_mut().enumerate() {
            *raw = slot_out[slot][frame];
            if context.slot_worker[slot] == worker {
                let target = MomentaryFxTarget::Instrument { index: slot };
                let mut sample = *raw * slot_volume[slot];
                if any_momentary {
                    let (fx_l, fx_r) = process_momentary_fx_states(
                        momentary.states,
                        target,
                        sample,
                        sample,
                        Some(momentary.retired),
                    );
                    sample = (fx_l + fx_r) * 0.5;
                    local_active |= momentary.states.iter().any(|fx| fx.target == target);
                }
                if context.measures_peaks {
                    slot_peaks[slot] = slot_peaks[slot].max(sample.abs());
                }
                match context.slot_route[slot] {
                    RenderPlanRoute::Direct => {
                        output.left[frame] += sample * slot_pan_gains[slot].0;
                        output.right[frame] += sample * slot_pan_gains[slot].1;
                    }
                    RenderPlanRoute::Bus(bus) => {
                        if bus >= context.bus_count || context.bus_worker[bus] != worker {
                            return Err(());
                        }
                        bus_input[bus][frame] += sample;
                    }
                }
            } else if *raw != 0.0 && context.slot_worker[slot] != u8::MAX {
                return Err(());
            }
        }
        output.left[frame] += preview_out[frame];
        output.right[frame] += preview_out[frame];
        output.source_active[frame] |= local_active;
        if any_source {
            let signals = SourceSignals {
                raw_slots: &raw_slots,
                slot_volume,
                bus_input,
            };
            resolve_source_signals(context, frame, &signals, &fx_sources, buses);
        }
    }
    if context.measures_peaks {
        for (slot, peak) in slot_peaks.into_iter().enumerate() {
            if context.slot_worker[slot] == worker {
                context
                    .signal_tap
                    .raise_peak(SignalSource::Instrument(slot), peak);
            }
        }
    }
    if !context.signals.is_empty() {
        for (slot, out) in slot_out.iter().enumerate() {
            let source = SignalSource::Instrument(slot);
            if context.slot_worker[slot] == worker && context.signals.contains(source) {
                let block = out[..frames].iter().copied();
                context
                    .signal_tap
                    .publish_mono(source, block, context.sample_rate);
            }
        }
    }
    let mut executed_cost = 0_u16;
    for (bus, lane) in buses.iter_mut().enumerate().take(context.bus_count) {
        let Some(lane) = lane else {
            continue;
        };
        executed_cost = executed_cost.saturating_add(mix_bus_output(
            context,
            frames,
            bus,
            lane,
            &bus_input[bus],
            &mut momentary,
            &mut output,
        )?);
    }
    Ok(executed_cost)
}

/// Runs one bus chain over the block on its staged input and adds its stereo output, its Play
/// FX and its activity; returns the chain's executed cost.
fn mix_bus_output(
    context: &MixStageContext<'_>,
    frames: usize,
    bus: usize,
    lane: &mut MixStageBus<'_>,
    input: &[f32],
    momentary: &mut MomentaryFxBank<'_>,
    output: &mut MixStageOutput<'_>,
) -> Result<u16, ()> {
    let MixStageBus {
        chain,
        scratch,
        spread,
    } = lane;
    chain.follow_tempo(&context.tempo, context.sample_rate);
    let cost = chain.process_block(
        scratch,
        input,
        frames,
        context.sample_rate,
        context.bus_idle_threshold,
        context.fx_activity_hold_frames,
    )?;
    if context.signals.contains(SignalSource::Bus(bus)) {
        let processed = if scratch.executed {
            scratch.processed_prefix.min(frames)
        } else {
            0
        };
        let block = scratch.mono_output[..processed]
            .iter()
            .copied()
            .chain(std::iter::repeat_n(0.0, frames - processed));
        context
            .signal_tap
            .publish_mono(SignalSource::Bus(bus), block, context.sample_rate);
    }
    let ramps = context.ramps;
    let ramping = ramps.mix_active();
    let target = MomentaryFxTarget::FxBus { index: bus };
    let mut peak = 0.0_f32;
    let any_momentary = !momentary.states.is_empty();
    for frame in 0..frames {
        let chain_ran = scratch.chain_ran[frame];
        let targeted = any_momentary && momentary.states.iter().any(|fx| fx.target == target);
        let tail_held = !chain_ran && targeted;
        let mono = scratch.mono_output[frame];
        let (fx_l, fx_r) = if any_momentary && (chain_ran || tail_held) {
            process_momentary_fx_states(
                momentary.states,
                target,
                mono,
                mono,
                Some(momentary.retired),
            )
        } else {
            (mono, mono)
        };
        let target_active = any_momentary && momentary.states.iter().any(|fx| fx.target == target);
        output.bus_active[frame] |= scratch.active[frame] || target_active;
        output.source_active[frame] |= target_active;
        if !chain_ran && !tail_held {
            continue;
        }
        let mono = (fx_l + fx_r) * 0.5;
        let frame_output = if chain_ran {
            BusChainFrameOutput {
                mono,
                auto_pan_pos: (!scratch.auto_pan_pos[frame].is_nan())
                    .then_some(scratch.auto_pan_pos[frame]),
                spread: scratch.spread,
            }
        } else {
            BusChainFrameOutput {
                mono,
                ..BusChainFrameOutput::default()
            }
        };
        let (volume, pan_gains) = if ramping {
            ramps.bus_gains_at(
                bus,
                frame as u32,
                context.bus_volume[bus],
                context.bus_pan_gains[bus],
            )
        } else {
            (context.bus_volume[bus], context.bus_pan_gains[bus])
        };
        if context.measures_peaks {
            peak = peak.max((mono * volume).abs());
        }
        let (bus_left, bus_right) =
            render_bus_stereo_output(frame_output, spread, pan_gains, volume);
        output.left[frame] += bus_left;
        output.right[frame] += bus_right;
    }
    if context.measures_peaks {
        context.signal_tap.raise_peak(SignalSource::Bus(bus), peak);
    }
    Ok(cost)
}

/// The Source and Source Tap of each bus FX slot that listens to one.
type BusFxSources = [[Option<(FxSource, FxSourceTap)>; BUS_SLOTS_PER_BUS]; BUS_COUNT];

/// The sources the run buses listen to. A slot listening to a bus or instrument that does not
/// exist hears silence; one listening to a bus another worker runs fails the pass.
fn bus_fx_sources(
    context: &MixStageContext<'_>,
    buses: &[Option<MixStageBus<'_>>; BUS_COUNT],
) -> Result<BusFxSources, ()> {
    let mut fx_sources = [[None; BUS_SLOTS_PER_BUS]; BUS_COUNT];
    for (lane, sources) in buses.iter().zip(&mut fx_sources).take(context.bus_count) {
        let Some(lane) = lane else {
            continue;
        };
        for (params, source) in lane.chain.slot_params.iter().zip(sources) {
            *source = params.source();
            if let Some((FxSource::Bus(source_bus), _)) = *source {
                if source_bus < context.bus_count
                    && context.bus_worker[source_bus] != context.worker
                {
                    return Err(());
                }
            }
        }
    }
    Ok(fx_sources)
}

/// One frame's signals an FX slot can listen to.
struct SourceSignals<'a> {
    raw_slots: &'a [f32; INSTRUMENT_SLOT_COUNT],
    slot_volume: &'a [f32; INSTRUMENT_SLOT_COUNT],
    bus_input: &'a [Vec<f32>; BUS_COUNT],
}

/// Resolves the signal each listening slot hears at `frame`; buses past the configured ones are
/// silent.
fn resolve_source_signals(
    context: &MixStageContext<'_>,
    frame: usize,
    signals: &SourceSignals<'_>,
    fx_sources: &BusFxSources,
    buses: &mut [Option<MixStageBus<'_>>; BUS_COUNT],
) {
    let bus_snapshot: [f32; BUS_COUNT] = std::array::from_fn(|bus| {
        if bus < context.bus_count {
            signals.bus_input[bus][frame]
        } else {
            0.0
        }
    });
    let ramped_bus_volume: [f32; BUS_COUNT];
    let bus_volume = if context.ramps.mix_active() {
        ramped_bus_volume = std::array::from_fn(|bus| {
            context
                .ramps
                .bus_gains_at(
                    bus,
                    frame as u32,
                    context.bus_volume.get(bus).copied().unwrap_or(1.0),
                    context
                        .bus_pan_gains
                        .get(bus)
                        .copied()
                        .unwrap_or((1.0, 1.0)),
                )
                .0
        });
        &ramped_bus_volume[..]
    } else {
        context.bus_volume
    };
    for (lane, sources) in buses.iter_mut().zip(fx_sources).take(context.bus_count) {
        let Some(lane) = lane else {
            continue;
        };
        for (slot, source) in sources.iter().enumerate() {
            let Some(source) = *source else {
                continue;
            };
            lane.scratch.source_signal[slot][frame] = resolve_fx_source(
                source,
                signals.raw_slots,
                signals.slot_volume,
                &bus_snapshot,
                bus_volume,
            );
        }
    }
}
