use super::*;
use crate::queue::{MUSICAL_QUEUE_CAPACITY, STRUCTURAL_QUEUE_CAPACITY};
use realtime_engine::synth::{
    default_synth_config, prepare_audio_config, prepare_instrument_slot_config,
    prepare_momentary_fx_start_with_epoch, FxBusConfig, FxBusSlotConfig, InstrumentMixerConfig,
    InstrumentSlotConfig, InstrumentsConfig, MasterFxConfig, MixerConfig, MixerRoute,
    MomentaryFxTarget, SampleBankConfig, SampleBuffer, DEFAULT_PAN_POSITIONS,
};
use std::collections::BTreeMap;

const RATE: u32 = 44_100;
const FRAMES: usize = 64;

fn source() -> (EngineEventSender, EngineSource) {
    let (tx, rx) = event_queue();
    let source =
        EngineSource::with_block_frames(rx, RATE, FRAMES, AutoStartLoads::RASPBERRY_LATENCY);
    (tx, source)
}

fn block(source: &mut EngineSource) -> Vec<f32> {
    (0..FRAMES * 2).map(|_| source.next().unwrap()).collect()
}

fn energy(samples: &[f32]) -> f32 {
    samples.iter().map(|sample| sample.abs()).sum()
}

fn synth_config() -> InstrumentsConfig {
    InstrumentsConfig {
        instruments: vec![InstrumentSlotConfig {
            fm: None,
            pluck: None,
            drum: None,
            kind: "synth".into(),
            synth: default_synth_config(),
            mixer: None,
            vibrato: Default::default(),
            voicing: Default::default(),
        }],
        mixer: None,
        pan_positions: DEFAULT_PAN_POSITIONS,
        master_volume: 100.0,
    }
}

fn sample_config() -> InstrumentsConfig {
    InstrumentsConfig {
        instruments: vec![InstrumentSlotConfig {
            fm: None,
            pluck: None,
            drum: None,
            kind: "sampler".into(),
            synth: default_synth_config(),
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
                slots: vec![FxBusSlotConfig::Kind("none".into())],
                pan_pos: DEFAULT_PAN_POSITIONS / 2,
                volume_pct: 100.0,
            }],
            master: Some(MasterFxConfig { slots: Vec::new() }),
        }),
        pan_positions: DEFAULT_PAN_POSITIONS,
        master_volume: 100.0,
    }
}

fn sample_bank() -> SampleBankConfig {
    let mut bank = SampleBankConfig::default();
    bank.slots[0].buffer = Some(SampleBuffer {
        samples: vec![0.8, -0.4, 0.2, -0.1, 0.05].into(),
        channels: 1,
        sample_rate: RATE,
    });
    bank
}

fn prepared(config: InstrumentsConfig) -> realtime_engine::synth::PreparedAudioConfig {
    prepared_with_bank(config, sample_bank())
}

fn prepared_with_bank(
    config: InstrumentsConfig,
    bank: SampleBankConfig,
) -> realtime_engine::synth::PreparedAudioConfig {
    prepare_audio_config(config, Some(vec![bank]), None, RATE)
}

fn none_slot() -> InstrumentSlotConfig {
    InstrumentSlotConfig {
        fm: None,
        pluck: None,
        drum: None,
        kind: "none".into(),
        synth: default_synth_config(),
        mixer: None,
        vibrato: Default::default(),
        voicing: Default::default(),
    }
}

fn long_sample_bank() -> SampleBankConfig {
    let mut bank = sample_bank();
    bank.slots[0].buffer = Some(SampleBuffer {
        samples: vec![0.8; 16_384].into(),
        channels: 1,
        sample_rate: RATE,
    });
    bank
}

#[test]
fn prepared_config_note_and_dynamic_control_cross_source_blocks() {
    let (tx, mut source) = source();
    tx.send(EngineEvent::SetPreparedAudioConfig {
        generation: 0,
        config: prepared(synth_config()),
    })
    .unwrap();
    tx.send(EngineEvent::NoteOn {
        instrument_slot: 0,
        note: 60,
        velocity: 120,
        duration_ms: 1_000,
        at: None,
    })
    .unwrap();
    let before = block(&mut source);
    assert!(energy(&before) > 0.0);

    tx.send(EngineEvent::SetSynthParam {
        instrument_slot: 0,
        generation: 0,
        param: realtime_engine::synth::SynthParamId::AmpGainPct,
        value: 0.0,
    })
    .unwrap();
    let gliding = block(&mut source);
    assert!(energy(&gliding) > 0.0);
    for _ in 0..(RATE as usize / 100).div_ceil(FRAMES) {
        let _ = block(&mut source);
    }
    let after = block(&mut source);
    assert!(energy(&after) < energy(&before) * 0.1);
}

#[test]
fn ordered_note_off_after_synth_to_sample_to_none_has_no_old_voice() {
    let (tx, mut source) = source();
    let sample = sample_config().instruments[0].clone();
    tx.send(EngineEvent::SetPreparedAudioConfig {
        generation: 0,
        config: prepared_with_bank(synth_config(), long_sample_bank()),
    })
    .unwrap();
    tx.send(EngineEvent::NoteOn {
        instrument_slot: 0,
        note: 36,
        velocity: 100,
        duration_ms: 50_000,
        at: None,
    })
    .unwrap();
    let _ = block(&mut source);

    tx.send(EngineEvent::SetPreparedInstrumentOwner {
        instrument_slot: 0,
        generation: 0,
        config: prepare_instrument_slot_config(sample),
        sample_bank: None,
    })
    .unwrap();
    tx.send(EngineEvent::NoteOn {
        instrument_slot: 0,
        note: 36,
        velocity: 100,
        duration_ms: 50_000,
        at: None,
    })
    .unwrap();
    let _ = block(&mut source);
    tx.send(EngineEvent::SetPreparedInstrumentOwner {
        instrument_slot: 0,
        generation: 0,
        config: prepare_instrument_slot_config(none_slot()),
        sample_bank: None,
    })
    .unwrap();
    tx.send(EngineEvent::NoteOff {
        instrument_slot: 0,
        note: 36,
        at: None,
    })
    .unwrap();
    let _ = block(&mut source);

    assert_eq!(source.engine.profile_snapshot().active_sample_voices, 0);
    assert_eq!(source.engine.profile_snapshot().active_synth_voices, 0);
}

#[test]
fn ordered_note_off_after_sample_to_synth_to_none_has_no_old_voice() {
    let (tx, mut source) = source();
    let synth = synth_config().instruments[0].clone();
    tx.send(EngineEvent::SetPreparedAudioConfig {
        generation: 0,
        config: prepared_with_bank(sample_config(), long_sample_bank()),
    })
    .unwrap();
    tx.send(EngineEvent::NoteOn {
        instrument_slot: 0,
        note: 36,
        velocity: 100,
        duration_ms: 50_000,
        at: None,
    })
    .unwrap();
    let _ = block(&mut source);

    tx.send(EngineEvent::SetPreparedInstrumentOwner {
        instrument_slot: 0,
        generation: 0,
        config: prepare_instrument_slot_config(synth),
        sample_bank: None,
    })
    .unwrap();
    tx.send(EngineEvent::NoteOn {
        instrument_slot: 0,
        note: 36,
        velocity: 100,
        duration_ms: 50_000,
        at: None,
    })
    .unwrap();
    let _ = block(&mut source);
    tx.send(EngineEvent::SetPreparedInstrumentOwner {
        instrument_slot: 0,
        generation: 0,
        config: prepare_instrument_slot_config(none_slot()),
        sample_bank: None,
    })
    .unwrap();
    tx.send(EngineEvent::NoteOff {
        instrument_slot: 0,
        note: 36,
        at: None,
    })
    .unwrap();
    let _ = block(&mut source);

    assert_eq!(source.engine.profile_snapshot().active_sample_voices, 0);
    assert_eq!(source.engine.profile_snapshot().active_synth_voices, 0);
}

#[test]
fn bus_and_master_routing_controls_bound_output_energy() {
    let config = prepared(sample_config());
    let (tx, mut source) = source();
    tx.send(EngineEvent::SetPreparedAudioConfig {
        generation: 0,
        config: config.clone(),
    })
    .unwrap();
    let _ = block(&mut source);
    send_sample_hit(&tx);
    let audible = block(&mut source);
    assert!(energy(&audible) > 0.0);

    tx.send(EngineEvent::SetFxBusMixer {
        bus_index: 0,
        generation: 0,
        pan_pos: None,
        volume_pct: Some(0.0),
    })
    .unwrap();
    settle_mixer_ramp(&mut source);
    send_sample_hit(&tx);
    assert!(energy(&block(&mut source)) < energy(&audible) * 0.01);

    tx.send(EngineEvent::SetFxBusMixer {
        bus_index: 0,
        generation: 0,
        pan_pos: None,
        volume_pct: Some(100.0),
    })
    .unwrap();
    send_sample_hit(&tx);
    let audible_before_master_mute = block(&mut source);
    assert!(energy(&audible_before_master_mute) > 0.0);

    tx.send(EngineEvent::SetMasterVolume {
        generation: 0,
        volume_pct: 0.0,
    })
    .unwrap();
    settle_mixer_ramp(&mut source);
    send_sample_hit(&tx);
    assert!(energy(&block(&mut source)) < f32::EPSILON);
}

/// Volume controls ramp over 5 ms, longer than one block here.
fn settle_mixer_ramp(source: &mut EngineSource) {
    for _ in 0..4 {
        let _ = block(source);
    }
}

#[test]
fn full_generation_rejects_stale_bus_mixer_latest_control() {
    let config = prepared(sample_config());
    let (tx, mut source) = source();
    tx.send(EngineEvent::SetPreparedAudioConfig {
        generation: 5,
        config: config.clone(),
    })
    .unwrap();
    let _ = block(&mut source);
    tx.send(EngineEvent::SetFxBusMixer {
        bus_index: 0,
        generation: 4,
        pan_pos: None,
        volume_pct: Some(0.0),
    })
    .unwrap();
    tx.send(EngineEvent::PreviewSample {
        instrument_slot: 0,
        generation: 5,
        buffer: sample_bank().slots[0].buffer.clone().unwrap(),
        velocity: 127,
    })
    .unwrap();
    assert!(energy(&block(&mut source)) > 0.0);
}

#[test]
fn momentary_fx_start_and_stop_follow_block_lifecycle() {
    let (tx, mut source) = source();
    tx.send(EngineEvent::NoteOn {
        instrument_slot: 0,
        note: 60,
        velocity: 100,
        duration_ms: 1_000,
        at: None,
    })
    .unwrap();
    let _ = block(&mut source);
    tx.send(EngineEvent::PreparedMomentaryFxStart {
        config: prepare_momentary_fx_start_with_epoch(
            "test".into(),
            0,
            "stutter".into(),
            BTreeMap::new(),
            MomentaryFxTarget::Global,
            RATE,
        )
        .unwrap(),
    })
    .unwrap();
    let _ = block(&mut source);
    assert_eq!(source.engine.profile_snapshot().active_momentary_fx, 1);
    tx.send(EngineEvent::MomentaryFxStop { epoch: 0 }).unwrap();
    let _ = block(&mut source);
    assert_eq!(source.engine.profile_snapshot().active_momentary_fx, 0);
}

#[test]
fn sample_preview_is_deterministic_for_the_same_fixture() {
    let run = || {
        let (tx, mut source) = source();
        tx.send(EngineEvent::SetPreparedAudioConfig {
            generation: 0,
            config: prepared(sample_config()),
        })
        .unwrap();
        tx.send(EngineEvent::PreviewSample {
            instrument_slot: 0,
            generation: 0,
            buffer: sample_bank().slots[0].buffer.clone().unwrap(),
            velocity: 127,
        })
        .unwrap();
        energy(&block(&mut source))
    };
    assert_eq!(run().to_bits(), run().to_bits());
}

#[test]
fn a_preview_queued_before_all_notes_off_never_sounds() {
    let (tx, mut source) = source();
    tx.send(EngineEvent::SetPreparedAudioConfig {
        generation: 0,
        config: prepared(sample_config()),
    })
    .unwrap();
    let _ = block(&mut source);
    tx.send(EngineEvent::PreviewSample {
        instrument_slot: 0,
        generation: 0,
        buffer: sample_bank().slots[0].buffer.clone().unwrap(),
        velocity: 127,
    })
    .unwrap();
    tx.send(EngineEvent::AllNotesOff).unwrap();
    assert_eq!(energy(&block(&mut source)), 0.0);
}

#[test]
fn superseding_coalesced_controls_are_applied_before_rendering() {
    let (tx, mut source) = source();
    tx.send(EngineEvent::SetPreparedAudioConfig {
        generation: 0,
        config: prepared(synth_config()),
    })
    .unwrap();
    tx.send(EngineEvent::NoteOn {
        instrument_slot: 0,
        note: 60,
        velocity: 100,
        duration_ms: 1_000,
        at: None,
    })
    .unwrap();
    for value in 0..=10_000 {
        tx.send(EngineEvent::SetMasterVolume {
            generation: 0,
            volume_pct: if value == 10_000 { 100.0 } else { 0.0 },
        })
        .unwrap();
    }
    assert!(energy(&block(&mut source)) > 0.0);
}

#[test]
fn emergency_all_notes_off_clears_voices_after_a_populated_queue() {
    let (tx, mut source) = source();
    for _ in 0..MUSICAL_QUEUE_CAPACITY {
        tx.send(EngineEvent::NoteOn {
            instrument_slot: 0,
            note: 60,
            velocity: 100,
            duration_ms: 1_000,
            at: None,
        })
        .unwrap();
    }
    tx.send(EngineEvent::AllNotesOff).unwrap();
    for _ in 0..400 {
        let _ = block(&mut source);
    }
    let snapshot = source.engine.profile_snapshot();
    assert_eq!(snapshot.active_synth_voices, 0);
}

#[test]
fn probe_mark_fence_spills_controls_into_following_source_blocks() {
    let (tx, mut source) = source();
    let (report_tx, report_rx) = std::sync::mpsc::sync_channel(1);
    for _ in 0..STRUCTURAL_QUEUE_CAPACITY {
        tx.send(EngineEvent::ProbeMark {
            sent_at: std::time::Instant::now(),
            report_tx: report_tx.clone(),
        })
        .unwrap();
    }
    tx.send(EngineEvent::NoteOn {
        instrument_slot: 0,
        note: 72,
        velocity: 100,
        duration_ms: 1_000,
        at: None,
    })
    .unwrap();
    let first = block(&mut source);
    assert_eq!(energy(&first), 0.0);
    assert!(report_rx.try_recv().is_ok());
    for _ in 0..STRUCTURAL_QUEUE_CAPACITY - 1 {
        assert_eq!(energy(&block(&mut source)), 0.0);
    }
    assert!(energy(&block(&mut source)) > 0.0);
}

/// The browser preview skips the slot mixer and buses, so routing checks play a real sampler hit.
fn send_sample_hit(tx: &EngineEventSender) {
    tx.send(EngineEvent::NoteOn {
        instrument_slot: 0,
        note: 36,
        velocity: 127,
        duration_ms: 1_000,
        at: None,
    })
    .unwrap();
}
