use super::telemetry::TelemetrySummary;
use crate::dsp_scenarios::ScenarioSpec;
use realtime_engine::synth::{DEFAULT_AUDIO_RENDER_QUANTUM_FRAMES, DEFAULT_AUDIO_SAMPLE_RATE};
use rodio_engine_source::{event_queue, EngineSource};
use std::time::Instant;

const MIN_BLOCK_FRAMES: usize = 32;
const MAX_BLOCK_FRAMES: usize = 2_048;
pub const PROFILE_WARMUP_SECONDS: u32 = 2;
pub const PROFILE_MEASUREMENT_OBSERVATIONS: usize = 4_096;
pub const PROFILE_MAX_MEASURE_FRAMES: usize = MAX_BLOCK_FRAMES;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WarmupPolicy {
    None,
    FixedTwoSeconds,
}

pub struct EngineSourceMeasurement {
    pub samples: Vec<f64>,
    pub telemetry: TelemetrySummary,
}

pub fn profile_block_frames() -> usize {
    env_usize("OCTESSERA_AUDIO_RENDER_QUANTUM_FRAMES")
        .unwrap_or(DEFAULT_AUDIO_RENDER_QUANTUM_FRAMES)
        .clamp(MIN_BLOCK_FRAMES, MAX_BLOCK_FRAMES)
}

pub fn profile_requested_block_frames() -> usize {
    env_usize("OCTESSERA_AUDIO_RENDER_QUANTUM_FRAMES")
        .unwrap_or(DEFAULT_AUDIO_RENDER_QUANTUM_FRAMES)
}

pub fn profile_measure_frames(block_frames: usize) -> usize {
    env_usize("OCTESSERA_PI_PROFILE_MEASURE_FRAMES")
        .unwrap_or(block_frames)
        .clamp(MIN_BLOCK_FRAMES, MAX_BLOCK_FRAMES)
}

pub fn profile_requested_measure_frames(block_frames: usize) -> usize {
    env_usize("OCTESSERA_PI_PROFILE_MEASURE_FRAMES").unwrap_or(block_frames)
}

pub fn profile_sample_rate() -> u32 {
    env_usize("OCTESSERA_PI_PROFILE_SAMPLE_RATE")
        .map(|value| value as u32)
        .unwrap_or(DEFAULT_AUDIO_SAMPLE_RATE)
}

pub fn measure_engine_source(
    scenario: &ScenarioSpec,
    sample_rate: u32,
    internal_block_frames: usize,
    measure_frames: usize,
    warmup_policy: WarmupPolicy,
    blocks: usize,
) -> Result<EngineSourceMeasurement, String> {
    if sample_rate == 0 {
        return Err("DSP profile sample rate must be greater than zero".into());
    }
    let (tx, rx) = event_queue();
    for event in &scenario.events {
        tx.send(event.clone())
            .map_err(|error| format!("engine event send failed: {error}"))?;
    }
    let (probe_tx, probe_rx) = std::sync::mpsc::sync_channel(1);
    tx.send(rodio_engine_source::EngineEvent::ProbeMark {
        sent_at: Instant::now(),
        report_tx: probe_tx,
    })
    .map_err(|error| format!("engine probe send failed: {error}"))?;
    let mut source = EngineSource::with_block_frames(
        rx,
        sample_rate,
        internal_block_frames,
        inline_auto_start_loads(),
    );
    let effective_block_frames = source.block_frames();
    wait_for_probe(
        &mut source,
        &probe_rx,
        scenario.events.len(),
        effective_block_frames,
    )?;
    if warmup_policy == WarmupPolicy::FixedTwoSeconds {
        let warmup_frames = sample_rate as usize * PROFILE_WARMUP_SECONDS as usize;
        consume_frames(&mut source, warmup_frames);
    }
    let start_snapshot = source.profile_snapshot();
    if warmup_policy == WarmupPolicy::FixedTwoSeconds {
        scenario.validate_snapshot("warmup", &start_snapshot)?;
    }
    let samples_per_block = measure_frames * 2;
    let block_seconds = measure_frames as f64 / sample_rate as f64;
    let mut timings = Vec::with_capacity(blocks);
    for block in 0..blocks {
        if let Some(param) = scenario.lfo {
            send_lfo_values(&tx, param, block)?;
        }
        let start = Instant::now();
        for _ in 0..samples_per_block {
            let _ = source.next();
        }
        timings.push(start.elapsed().as_secs_f64() / block_seconds);
    }
    let end_snapshot = source.profile_snapshot();
    scenario.validate_snapshot("measurement", &end_snapshot)?;
    Ok(EngineSourceMeasurement {
        samples: timings,
        telemetry: TelemetrySummary::new(start_snapshot, end_snapshot)?,
    })
}

/// The board's Latency Auto start loads: the profile renders inline, as Latency does.
pub(crate) fn inline_auto_start_loads() -> realtime_engine::synth::AutoStartLoads {
    crate::audio::AudioProfile::from_optimization(playback_runtime::AudioOptimization::Latency)
        .auto_start_loads
}

/// Every 7 blocks (~20 ms at 128 frames), one sine LFO value on every synth slot.
fn send_lfo_values(
    tx: &rodio_engine_source::EngineEventSender,
    param: realtime_engine::synth::SynthParamId,
    block: usize,
) -> Result<(), String> {
    const LFO_BLOCKS: usize = 7;
    if !block.is_multiple_of(LFO_BLOCKS) {
        return Ok(());
    }
    let phase = (block / LFO_BLOCKS) as f32 * 0.1;
    let value = match param {
        realtime_engine::synth::SynthParamId::Osc1DetuneCents => 50.0 * phase.sin(),
        _ => 50.0 + 40.0 * phase.sin(),
    };
    for slot in 0..realtime_engine::synth::INSTRUMENT_SLOT_COUNT {
        tx.send(rodio_engine_source::EngineEvent::SetVoiceParam {
            instrument_slot: slot as u8,
            generation: 0,
            param: realtime_engine::synth::VoiceParam::Synth(param),
            value,
        })
        .map_err(|error| format!("LFO event send failed: {error}"))?;
    }
    Ok(())
}

fn wait_for_probe(
    source: &mut EngineSource,
    probe_rx: &std::sync::mpsc::Receiver<u128>,
    event_count: usize,
    block_frames: usize,
) -> Result<(), String> {
    let max_samples = event_count.saturating_add(2) * block_frames * 2;
    for _ in 0..max_samples {
        let _ = source.next();
        if probe_rx.try_recv().is_ok() {
            return Ok(());
        }
    }
    Err("engine application probe did not cross the audio execution barrier".into())
}

fn consume_frames(source: &mut EngineSource, frames: usize) {
    for _ in 0..frames * 2 {
        let _ = source.next();
    }
}

fn env_usize(key: &str) -> Option<usize> {
    std::env::var(key)
        .ok()
        .and_then(|value| value.parse::<usize>().ok())
}

#[cfg(test)]
mod tests {
    use super::{
        measure_engine_source, WarmupPolicy, PROFILE_MEASUREMENT_OBSERVATIONS,
        PROFILE_WARMUP_SECONDS,
    };
    use crate::dsp_scenarios::{profile_scenarios, ProfileMode};

    #[test]
    fn sample_measurement_excludes_warmup_and_keeps_all_voices() {
        let scenario = profile_scenarios(44_100, ProfileMode::Baseline)
            .into_iter()
            .find(|scenario| scenario.name == "sample_cross_slot_64")
            .unwrap();
        let measurement = measure_engine_source(
            &scenario,
            44_100,
            64,
            32,
            WarmupPolicy::FixedTwoSeconds,
            PROFILE_MEASUREMENT_OBSERVATIONS,
        )
        .unwrap();

        assert_eq!(PROFILE_WARMUP_SECONDS, 2);
        assert_eq!(measurement.samples.len(), PROFILE_MEASUREMENT_OBSERVATIONS);
        assert_eq!(measurement.telemetry.end_snapshot.active_sample_voices, 64);
    }

    #[test]
    fn historical_sample_profiles_do_not_receive_the_new_warmup() {
        let scenario = profile_scenarios(44_100, ProfileMode::Full)
            .into_iter()
            .find(|scenario| scenario.name == "sample_ramp_1")
            .unwrap();
        let measurement =
            measure_engine_source(&scenario, 44_100, 64, 32, WarmupPolicy::None, 1).unwrap();

        assert_eq!(measurement.telemetry.end_snapshot.active_sample_voices, 1);
    }
}
