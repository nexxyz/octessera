use super::*;
use crate::synth::{
    FxBusConfig, FxBusSlotConfig, InstrumentMixerConfig, InstrumentSlotConfig, InstrumentsConfig,
    MixerConfig, SampleBankConfig, SampleBuffer,
};
use serde_json::json;
use std::collections::BTreeMap;

#[test]
fn block_render_matches_repeated_stereo_samples_for_synth() {
    let mut block = SynthEngine::new(44_100);
    let mut reference = SynthEngine::new(44_100);
    block.note_on(0, 60, 96, 1_000);
    reference.note_on(0, 60, 96, 1_000);
    assert_block_matches_reference(&mut block, &mut reference, 128);
}

#[test]
fn block_render_matches_repeated_stereo_samples_for_fx() {
    let config = delay_bus_config();
    let mut block = SynthEngine::new(44_100);
    let mut reference = SynthEngine::new(44_100);
    block.set_instruments(config.clone());
    reference.set_instruments(config);
    block.note_on(0, 60, 96, 1_000);
    reference.note_on(0, 60, 96, 1_000);
    assert_block_matches_reference(&mut block, &mut reference, 256);
}

#[test]
fn block_render_matches_repeated_stereo_samples_for_multi_slot_synth() {
    let mut block = SynthEngine::new(44_100);
    let mut reference = SynthEngine::new(44_100);
    for (slot, note, velocity) in [(0, 60, 96), (1, 64, 88), (2, 67, 104), (3, 72, 72)] {
        block.note_on(slot, note, velocity, 1_000);
        reference.note_on(slot, note, velocity, 1_000);
    }

    assert_block_matches_reference(&mut block, &mut reference, 256);
}

#[test]
fn block_render_matches_repeated_stereo_samples_for_multi_slot_samples() {
    let mut block = multi_slot_sample_engine();
    let mut reference = multi_slot_sample_engine();
    for (slot, velocity) in [(0, 127), (1, 96), (2, 80), (3, 112)] {
        block.note_on(slot, 36, velocity, 1_000);
        reference.note_on(slot, 36, velocity, 1_000);
    }
    assert_eq!(block.profile_snapshot().active_sample_voices, 4);
    assert_eq!(reference.profile_snapshot().active_sample_voices, 4);

    assert_block_matches_reference(&mut block, &mut reference, 8);
}

#[test]
fn note_on_keeps_synth_voice_instrument_slot_aligned_with_pool() {
    let mut engine = SynthEngine::new(44_100);
    for slot in 0..INSTRUMENT_SLOT_COUNT {
        engine.note_on(slot as u8, 60 + slot as u8, 96, 1_000);
    }

    for slot in 0..INSTRUMENT_SLOT_COUNT {
        for &lane in engine
            .synth_voice_pool
            .slot_lanes(slot)
            .expect("home lanes")
        {
            let voice = engine.synth_voice_pool.lane(lane).expect("home lane");
            assert_eq!(voice.instrument_slot as usize, slot);
        }
    }
}

pub(super) fn assert_block_matches_reference(
    block: &mut SynthEngine,
    reference: &mut SynthEngine,
    frames: usize,
) {
    let mut left = Vec::new();
    let mut right = Vec::new();
    let mut out = Vec::new();
    block.render_interleaved_block(frames, &mut left, &mut right, &mut out);
    let mut expected = Vec::with_capacity(frames * 2);
    for _ in 0..frames {
        let (l, r) = reference.next_stereo_sample();
        expected.push(l);
        expected.push(r);
    }
    assert_eq!(out.len(), expected.len());
    for (idx, (actual, expected)) in out.iter().zip(expected).enumerate() {
        assert_eq!(actual.to_bits(), expected.to_bits(), "sample {idx}");
    }
}

pub(super) fn delay_bus_config() -> InstrumentsConfig {
    let synth = default_synth_config();
    InstrumentsConfig {
        instruments: vec![InstrumentSlotConfig {
            fm: None,
            pluck: None,
            drum: None,
            kind: "synth".to_string(),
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
                    kind: "delay".to_string(),
                    params: [
                        ("timeMs".to_string(), json!(35.0)),
                        ("feedback".to_string(), json!(0.25)),
                        ("mixPct".to_string(), json!(35.0)),
                    ]
                    .into_iter()
                    .collect::<BTreeMap<_, _>>(),
                }],
                pan_pos: DEFAULT_PAN_POSITIONS / 2,
                volume_pct: 100.0,
            }],
            master: None,
        }),
        pan_positions: DEFAULT_PAN_POSITIONS,
        master_volume: 100.0,
    }
}

pub(super) fn multi_slot_sample_engine() -> SynthEngine {
    let mut engine = SynthEngine::new(48_000);
    engine.set_instruments(InstrumentsConfig {
        instruments: (0..INSTRUMENT_SLOT_COUNT)
            .map(|_| InstrumentSlotConfig {
                fm: None,
                pluck: None,
                drum: None,
                kind: "sampler".to_string(),
                synth: default_synth_config(),
                mixer: None,
                vibrato: Default::default(),
                voicing: Default::default(),
            })
            .collect(),
        mixer: None,
        pan_positions: DEFAULT_PAN_POSITIONS,
        master_volume: 100.0,
    });
    engine.set_sample_banks(
        (0..INSTRUMENT_SLOT_COUNT)
            .map(|slot| sample_bank(vec![1.0 - slot as f32 * 0.1, 0.5, 0.25, 0.0]))
            .collect(),
    );
    engine
}

pub(super) fn sample_bank(samples: Vec<f32>) -> SampleBankConfig {
    let mut bank = SampleBankConfig::default();
    bank.slots[0].buffer = Some(sample_buffer(samples));
    bank
}

pub(super) fn sample_buffer(samples: Vec<f32>) -> SampleBuffer {
    SampleBuffer {
        samples: samples.into(),
        channels: 1,
        sample_rate: 48_000,
    }
}

#[test]
fn serial_frames_flag_output_over_full_scale_until_taken() {
    let mut engine = SynthEngine::new(48_000);
    let silent = [0.0_f32; INSTRUMENT_SLOT_COUNT];
    let frame = |engine: &mut SynthEngine, preview: f32| engine.mix_frame_for_test(silent, preview);
    assert_eq!(frame(&mut engine, 1.0), (1.0, 1.0));
    assert!(!engine.take_output_clipped());

    assert_eq!(frame(&mut engine, 1.5), (1.0, 1.0));
    frame(&mut engine, 0.25);
    assert!(engine.take_output_clipped());
    frame(&mut engine, 0.25);
    assert!(!engine.take_output_clipped());

    engine.master_volume = 0.5;
    frame(&mut engine, 1.5);
    assert!(!engine.take_output_clipped());
}

#[cfg(feature = "routing-tree-executor")]
#[test]
fn persistent_blocks_flag_output_over_full_scale_until_taken() {
    let mut engine = SynthEngine::new(48_000);
    let block = |engine: &mut SynthEngine, peak: f32| {
        let mut left = [0.25, -peak, 0.5];
        let mut right = [0.0, 0.25, peak];
        engine.finish_master_block(3, &mut left, &mut right);
        (left, right)
    };
    block(&mut engine, 1.0);
    assert!(!engine.take_output_clipped());

    let (left, right) = block(&mut engine, 1.25);
    assert_eq!((left[1], right[2]), (-1.0, 1.0));
    assert!(engine.take_output_clipped());
    block(&mut engine, 0.5);
    assert!(!engine.take_output_clipped());
}

include!("scalar_fx_tests.rs");
include!("scalar_param_contract_tests.rs");
include!("scalar_control_tests.rs");
