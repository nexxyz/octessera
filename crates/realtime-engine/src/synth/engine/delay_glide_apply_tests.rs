use super::super::fx::FxBusState;
use super::super::fx_param::FxParamId;
use super::super::types::FilterType;
use super::*;
use crate::synth::{
    default_synth_config, FxBusConfig, FxBusSlotConfig, InstrumentMixerConfig,
    InstrumentSlotConfig, InstrumentsConfig, MixerConfig, MixerRoute, DEFAULT_PAN_POSITIONS,
};
use serde_json::json;

const SAMPLE_RATE: u32 = 48_000;

fn config(time_ms: f32, cutoff_hz: f32) -> InstrumentsConfig {
    let mut synth = default_synth_config();
    synth.filter.cutoff_hz = cutoff_hz;
    synth.filter.kind = FilterType::Lowpass;
    InstrumentsConfig {
        instruments: vec![InstrumentSlotConfig {
            fm: None,
            pluck: None,
            drum: None,
            kind: "synth".into(),
            synth,
            mixer: Some(InstrumentMixerConfig {
                route: MixerRoute::FxBus(0),
                pan_pos: DEFAULT_PAN_POSITIONS / 2,
                volume: 100.0,
            }),
            vibrato: Default::default(),
            voicing: Default::default(),
        }],
        mixer: Some(MixerConfig {
            buses: vec![FxBusConfig {
                slots: vec![FxBusSlotConfig::Config {
                    kind: "delay".into(),
                    params: [("timeMs".to_string(), json!(time_ms))].into(),
                }],
                ..FxBusConfig::default()
            }],
            master: None,
        }),
        pan_positions: DEFAULT_PAN_POSITIONS,
        master_volume: 100.0,
    }
}

fn read_head(engine: &SynthEngine) -> f32 {
    match &engine.bus_mix.chains[0].slot_state[0] {
        FxBusState::Delay { cache, .. } => cache.current_samples(),
        _ => panic!("delay state"),
    }
}

fn render(engine: &mut SynthEngine, frames: usize) {
    let (mut left, mut right, mut out) = (Vec::new(), Vec::new(), Vec::new());
    engine.render_interleaved_block(frames, &mut left, &mut right, &mut out);
}

#[test]
fn a_synth_edit_during_a_delay_time_glide_leaves_the_read_head_gliding() {
    let mut engine = SynthEngine::new(SAMPLE_RATE);
    engine.set_instruments(config(100.0, 2_000.0));
    engine.note_on(0, 60, 100, 1_000);
    render(&mut engine, 256);
    assert_eq!(read_head(&engine), 4_800.0);
    engine.set_fx_bus_param(0, 0, FxParamId::TimeMs, 300.0);
    render(&mut engine, 256);
    let gliding = read_head(&engine);
    assert!(gliding > 4_800.0 && gliding < 14_000.0, "{gliding}");

    engine.set_instruments(config(300.0, 1_200.0));
    assert_eq!(
        read_head(&engine),
        gliding,
        "the edit leaves the glide alone"
    );
    render(&mut engine, 256);
    assert!(read_head(&engine) > gliding && read_head(&engine) < 14_400.0);
}

#[test]
fn a_load_with_another_delay_time_lands_the_read_head_on_it() {
    let mut engine = SynthEngine::new(SAMPLE_RATE);
    engine.set_instruments(config(100.0, 2_000.0));
    render(&mut engine, 256);
    engine.set_instruments(config(300.0, 2_000.0));
    assert!((read_head(&engine) - 14_400.0).abs() < 0.01);
}

fn echo_config(time_ms: f32) -> InstrumentsConfig {
    let mut config = config(time_ms, 20_000.0);
    config.instruments[0].synth.amp_env.release_ms = 1.0;
    config.mixer.as_mut().unwrap().buses[0].slots = vec![FxBusSlotConfig::Config {
        kind: "delay".into(),
        params: [
            ("timeMs".to_string(), json!(time_ms)),
            ("feedback".to_string(), json!(0.98)),
            ("mixPct".to_string(), json!(50.0)),
        ]
        .into(),
    }];
    config
}

/// The loudest output in each of `windows` windows of `window` frames.
fn window_peaks(
    engine: &mut SynthEngine,
    window: usize,
    windows: usize,
    mut render_block: impl FnMut(&mut SynthEngine, usize) -> Vec<f32>,
) -> Vec<f32> {
    (0..windows)
        .map(|_| {
            render_block(engine, window)
                .iter()
                .fold(0.0_f32, |peak, sample| peak.max(sample.abs()))
        })
        .collect()
}

fn render_out(engine: &mut SynthEngine, frames: usize) -> Vec<f32> {
    let (mut left, mut right, mut out) = (Vec::new(), Vec::new(), Vec::new());
    engine.render_interleaved_block(frames, &mut left, &mut right, &mut out);
    out
}

#[test]
fn a_short_hit_on_a_long_bus_delay_still_echoes_after_the_activity_hold() {
    let mut engine = SynthEngine::new(SAMPLE_RATE);
    engine.set_instruments(echo_config(500.0));
    engine.note_on(0, 60, 100, 5);
    let window = SAMPLE_RATE as usize / 20;
    let peaks = window_peaks(&mut engine, window, 40, render_out);
    assert!(peaks[0] > 1.0e-2, "dry hit {peaks:?}");
    assert!(peaks[5] < 1.0e-5, "silent gap before the echo {peaks:?}");
    for echo in [10, 20, 30] {
        assert!(peaks[echo] > 1.0e-3, "echo at window {echo}: {peaks:?}");
    }
}

#[test]
fn a_short_hit_on_a_long_glitch_slice_still_repeats_after_the_activity_hold() {
    let mut engine = SynthEngine::new(SAMPLE_RATE);
    let mut config = echo_config(500.0);
    config.mixer.as_mut().unwrap().buses[0].slots = vec![FxBusSlotConfig::Config {
        kind: "glitch".into(),
        params: [
            ("chancePct".to_string(), json!(100.0)),
            ("sliceMs".to_string(), json!(500.0)),
            ("mixPct".to_string(), json!(100.0)),
        ]
        .into(),
    }];
    engine.set_instruments(config);
    let window = SAMPLE_RATE as usize / 20;
    let _ = window_peaks(&mut engine, window, 5, render_out);
    engine.note_on(0, 60, 100, 5);
    let peaks = window_peaks(&mut engine, window, 40, render_out);
    let repeats = peaks.iter().skip(5).filter(|peak| **peak > 1.0e-3).count();
    assert!(repeats >= 2, "{peaks:?}");
}

#[cfg(feature = "routing-tree-executor")]
#[test]
fn routing_tree_a_short_hit_on_a_long_bus_delay_still_echoes() {
    const BLOCK: usize = 120;
    let mut engine = SynthEngine::new(SAMPLE_RATE);
    engine.set_instruments(echo_config(500.0));
    engine.note_on(0, 60, 100, 5);
    let (lifecycle, mut runtime) =
        SourceWorkerLifecycle::start_routing_tree_prewarmed(&mut engine, BLOCK)
            .expect("routing-tree runtime");
    runtime.set_deadline_for_test(crate::test_hang_guard::TEST_HANG_GUARD);
    let mut left = vec![0.0; BLOCK];
    let mut right = vec![0.0; BLOCK];
    let mut out = vec![0.0; BLOCK * 2];
    let window = SAMPLE_RATE as usize / 20;
    let peaks = window_peaks(&mut engine, window, 12, |engine, frames| {
        let mut window_out = Vec::with_capacity(frames * 2);
        for _ in 0..frames / BLOCK {
            assert_eq!(
                engine.render_interleaved_block_with_source_runtime(
                    &mut runtime,
                    BLOCK,
                    &mut left,
                    &mut right,
                    &mut out,
                ),
                SourceWorkerRenderDisposition::Fresh
            );
            window_out.extend_from_slice(&out);
        }
        window_out
    });
    assert!(peaks[5] < 1.0e-5, "silent gap before the echo {peaks:?}");
    assert!(peaks[10] > 1.0e-3, "first echo {peaks:?}");
    drop(runtime);
    lifecycle.shutdown();
}
