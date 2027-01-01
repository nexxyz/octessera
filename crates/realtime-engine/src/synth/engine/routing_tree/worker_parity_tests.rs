use super::super::*;
use crate::synth::{
    FxParamId, FxParamMutation, SampleBankParamId, SampleLoopMode, SamplePlaybackConfig,
    ScalarMutation,
};

mod fx_chains;
mod mix_stage;
mod voice_kinds;

/// Test samples are recorded at 44.1 kHz, so the 48 kHz cases resample them.
const SAMPLE_BUFFER_RATE: u32 = 44_100;
/// The shipped 44.1 kHz (`platform-capabilities.json`), plus 48 kHz as cheap coverage of
/// rate-dependent timing.
const RATES: [u32; 2] = [44_100, 48_000];
const BLOCK: usize = 128;

const PLAY_FX_TYPES: [&str; 11] = [
    "stutter",
    "freeze",
    "filter_sweep",
    "pitch_shift",
    "tape_stop",
    "reverse",
    "trance_gate",
    "dub_throw",
    "wash",
    "hp_riser",
    "crush",
];

fn one_instrument_config(kind: &str, route: &str) -> InstrumentsConfig {
    InstrumentsConfig {
        instruments: vec![InstrumentSlotConfig {
            fm: (kind == "fm").then(FmConfig::default),
            pluck: (kind == "pluck").then(PluckConfig::default),
            drum: (kind == "drum").then(DrumConfig::default),
            kind: kind.into(),
            synth: default_synth_config(),
            mixer: Some(InstrumentMixerConfig {
                route: MixerRoute::from_wire_name(route).unwrap(),
                pan_pos: DEFAULT_PAN_POSITIONS / 2,
                volume: 100.0,
            }),
            vibrato: Default::default(),
            voicing: Default::default(),
        }],
        mixer: Some(MixerConfig {
            buses: vec![FxBusConfig {
                slots: vec![FxBusSlotConfig::Kind("delay".into())],
                ..FxBusConfig::default()
            }],
            master: None,
        }),
        pan_positions: DEFAULT_PAN_POSITIONS,
        master_volume: 100.0,
    }
}

/// Renders 1.25 s on the routing-tree workers and inline, asserting identical output, so a
/// released note's tail and five repeats of the default 250 ms bus delay are compared.
/// `control(engine, block, routed)` runs at each routed block's control point and before each
/// inline block. The workers dispatch one block ahead, so every untimed control, Global or
/// worker-owned, reaches the routed output one block after its control point.
fn assert_worker_render_matches_inline(
    routed: &mut SynthEngine,
    inline: &mut SynthEngine,
    label: &str,
    control: impl Fn(&mut SynthEngine, usize, bool),
) {
    assert_worker_render_within(routed, inline, label, 0.0, control);
}

/// As [`assert_worker_render_matches_inline`], but each sample may differ by `tolerance` times
/// the larger of the two samples' magnitudes and 1.0; at 0.0 the samples must be bit-identical.
fn assert_worker_render_within(
    routed: &mut SynthEngine,
    inline: &mut SynthEngine,
    label: &str,
    tolerance: f32,
    control: impl Fn(&mut SynthEngine, usize, bool),
) {
    let (lifecycle, mut runtime) =
        SourceWorkerLifecycle::start_routing_tree_prewarmed(routed, BLOCK)
            .expect("routing-tree runtime");
    runtime.set_deadline_for_test(crate::test_hang_guard::TEST_HANG_GUARD);
    let mut left = vec![0.0; BLOCK];
    let mut right = vec![0.0; BLOCK];
    let mut routed_out = vec![0.0; BLOCK * 2];
    let mut inline_left = Vec::new();
    let mut inline_right = Vec::new();
    let mut inline_out = Vec::new();
    let mut peak = 0.0_f32;
    for block in 0..(routed.sample_rate as usize * 5 / 4).div_ceil(BLOCK) {
        control(inline, block, false);
        assert_eq!(
            routed.render_interleaved_block_with_source_runtime_ready_with_controls(
                &mut runtime,
                BLOCK,
                &mut left,
                &mut right,
                &mut routed_out,
                |engine| {
                    control(engine, block, true);
                    Ok(())
                },
            ),
            SourceWorkerRenderDisposition::Fresh,
            "{label} block {block}"
        );
        inline.render_interleaved_block(
            BLOCK,
            &mut inline_left,
            &mut inline_right,
            &mut inline_out,
        );
        for (index, (routed, inline)) in routed_out.iter().zip(&inline_out).enumerate() {
            let matches = if tolerance == 0.0 {
                routed.to_bits() == inline.to_bits()
            } else {
                (routed - inline).abs() <= tolerance * routed.abs().max(inline.abs()).max(1.0)
            };
            assert!(
                matches,
                "{label} block {block} sample {index}: {routed} vs {inline}"
            );
            peak = peak.max(inline.abs());
        }
    }
    assert!(peak > 1.0e-3, "{label} rendered silence");
    drop(runtime);
    lifecycle.shutdown();
}

#[test]
fn every_play_fx_type_renders_the_same_on_the_routing_tree_workers() {
    for (rate, fx_type) in RATES
        .into_iter()
        .flat_map(|rate| PLAY_FX_TYPES.map(|fx| (rate, fx)))
    {
        for target in [
            MomentaryFxTarget::Instrument { index: 0 },
            MomentaryFxTarget::FxBus { index: 0 },
            MomentaryFxTarget::Global,
        ] {
            let label = format!("{fx_type} on {target:?} at {rate} Hz");
            let mut routed = SynthEngine::new(rate);
            let mut inline = SynthEngine::new(rate);
            for engine in [&mut routed, &mut inline] {
                engine.set_instruments(one_instrument_config("synth", "fx_bus_1"));
                let start = prepare_momentary_fx_start_with_epoch(
                    "fx".into(),
                    1,
                    fx_type.into(),
                    BTreeMap::new(),
                    target,
                    rate,
                )
                .unwrap();
                drop(engine.apply_prepared_momentary_fx_start(start));
                engine.note_on(0, 60, 100, 200);
            }
            assert_worker_render_matches_inline(
                &mut routed,
                &mut inline,
                &label,
                |engine, block, routed| {
                    if block + usize::from(routed) == 41 {
                        drop(engine.momentary_fx_stop_by_epoch(1));
                    }
                },
            );
        }
    }
}

#[test]
fn a_global_play_fx_press_and_an_untimed_note_start_on_the_same_routing_tree_block() {
    for rate in RATES {
        let mut routed = SynthEngine::new(rate);
        let mut inline = SynthEngine::new(rate);
        for engine in [&mut routed, &mut inline] {
            engine.set_instruments(one_instrument_config("synth", "direct"));
            engine.note_on(0, 60, 100, 2_000);
        }
        assert_worker_render_matches_inline(
            &mut routed,
            &mut inline,
            &format!("Global crush with a note at {rate} Hz"),
            |engine, block, routed| {
                if block + usize::from(routed) == 20 {
                    let start = prepare_momentary_fx_start_with_epoch(
                        "fx".into(),
                        1,
                        "crush".into(),
                        BTreeMap::new(),
                        MomentaryFxTarget::Global,
                        rate,
                    )
                    .unwrap();
                    drop(engine.apply_prepared_momentary_fx_start(start));
                    engine.note_on(0, 67, 100, 300);
                }
            },
        );
    }
}

#[test]
fn looping_sampler_renders_the_same_on_the_routing_tree_workers() {
    let samples: Vec<f32> = (0..4_000)
        .map(|frame| (frame as f32 * 0.07).sin() * 0.5)
        .collect();
    let cases = RATES.into_iter().flat_map(|rate| {
        [
            (SampleLoopMode::Forward, 0.0, "direct"),
            (SampleLoopMode::Forward, 10.0, "direct"),
            (SampleLoopMode::Forward, 30.0, "direct"),
            (SampleLoopMode::PingPong, 10.0, "direct"),
            (SampleLoopMode::Forward, 10.0, "fx_bus_1"),
            (SampleLoopMode::Forward, 3.0, "fx_bus_1"),
            (SampleLoopMode::PingPong, 10.0, "fx_bus_1"),
        ]
        .map(|(loop_mode, fade_ms, route)| (rate, loop_mode, fade_ms, route))
    });
    for (rate, loop_mode, loop_fade_ms, route) in cases {
        let mut bank = SampleBankConfig::default();
        bank.slots[0].buffer = Some(SampleBuffer {
            samples: samples.clone().into(),
            channels: 1,
            sample_rate: SAMPLE_BUFFER_RATE,
        });
        bank.slots[0].playback = SamplePlaybackConfig {
            loop_mode,
            start_pct: 5.0,
            loop_start_pct: 20.0,
            loop_end_pct: 70.0,
            loop_fade_ms,
        };
        let mut banks = vec![SampleBankConfig::default(); INSTRUMENT_SLOT_COUNT];
        banks[0] = bank;
        let mut routed = SynthEngine::new(rate);
        let mut inline = SynthEngine::new(rate);
        for engine in [&mut routed, &mut inline] {
            engine.set_instruments(one_instrument_config("sampler", route));
            drop(engine.set_sample_banks(banks.clone()));
            engine.note_on(0, 36, 110, 400);
        }
        assert_worker_render_matches_inline(
            &mut routed,
            &mut inline,
            &format!("{loop_mode:?} loop, {loop_fade_ms} ms fade, via {route} at {rate} Hz"),
            |engine, block, routed| {
                if block + usize::from(routed) == 60 {
                    assert_eq!(
                        engine.set_sample_bank_param_typed(
                            0,
                            SampleBankParamId::FilterCutoffHz,
                            700.0
                        ),
                        ScalarMutation::Changed
                    );
                }
            },
        );
    }
}

#[test]
fn level_glides_render_the_same_on_the_routing_tree_workers() {
    for rate in RATES {
        let mut routed = SynthEngine::new(rate);
        let mut inline = SynthEngine::new(rate);
        for engine in [&mut routed, &mut inline] {
            engine.set_instruments(one_instrument_config("synth", "direct"));
            engine.note_on(0, 60, 100, 2_000);
        }
        assert_worker_render_matches_inline(
            &mut routed,
            &mut inline,
            &format!("level glides at {rate} Hz"),
            |engine, block, routed| {
                if block + usize::from(routed) == 2 {
                    engine.set_synth_param_typed(0, crate::synth::SynthParamId::AmpGainPct, 30.0);
                    engine.set_synth_param_typed(0, crate::synth::SynthParamId::Osc1LevelPct, 20.0);
                }
            },
        );
    }
}

#[test]
fn mixer_gain_ramps_render_the_same_on_the_routing_tree_workers() {
    for (rate, route) in RATES
        .into_iter()
        .flat_map(|rate| ["direct", "fx_bus_1"].map(|route| (rate, route)))
    {
        let mut routed = SynthEngine::new(rate);
        let mut inline = SynthEngine::new(rate);
        for engine in [&mut routed, &mut inline] {
            engine.set_instruments(one_instrument_config("synth", route));
            engine.note_on(0, 60, 100, 2_000);
        }
        assert_worker_render_matches_inline(
            &mut routed,
            &mut inline,
            &format!("mixer ramps via {route} at {rate} Hz"),
            |engine, block, routed| {
                let worker_block = if routed { block + 1 } else { block };
                if worker_block == 10 {
                    assert_eq!(engine.set_master_volume(40.0), ScalarMutation::Changed);
                }
                if worker_block == 20 {
                    engine.set_instrument_mixer(0, Some(30.0), Some(0));
                }
                if worker_block == 21 {
                    engine.set_instrument_mixer(0, Some(90.0), None);
                }
                if worker_block == 30 {
                    engine.set_fx_bus_mixer(0, Some(DEFAULT_PAN_POSITIONS - 1), Some(20.0));
                }
            },
        );
    }
}
