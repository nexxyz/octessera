use super::*;
use realtime_engine::synth::{
    default_synth_config, prepare_audio_config, prepare_fx_bus_slot, prepare_global_fx_slot,
    prepare_instrument_slot_config, prepare_momentary_fx_start_with_epoch,
    prepare_momentary_fx_update, FxBusConfig, FxBusSlotConfig, InstrumentSlotConfig,
    InstrumentsConfig, MasterFxConfig, MixerConfig, MixerRoute, MomentaryFxTarget,
    SampleBankConfig, SampleBankParamId, SampleBuffer, SourceWorkerHealth, SynthParamId,
    VoiceParam, DEFAULT_PAN_POSITIONS, INSTRUMENT_SLOT_COUNT,
};
use serde_json::json;
use std::collections::BTreeMap;

const RATE: u32 = 44_100;
const BLOCK_FRAMES: usize = 128;

#[cfg(feature = "routing-tree-executor")]
#[test]
fn routing_tree_owner_without_source_clock_retires_incoming_payload() {
    let (tx, rx) = event_queue();
    let (mut source, retired_rx) =
        EngineSource::with_routing_tree_test_retirement_receiver(rx, RATE, BLOCK_FRAMES);
    tx.send(EngineEvent::SetPreparedInstrumentOwner {
        instrument_slot: 0,
        generation: 1,
        config: prepare_instrument_slot_config(instrument("sampler", "direct")),
        sample_bank: Some(sample_bank(0.5)),
    })
    .unwrap();

    assert_eq!(source.drain_control_events().config_events, 1);
    assert_eq!(source.owner_generations.instrument[0], 0);
    assert_eq!(source.owner_generations.sample[0], 0);
    let item = retired_rx
        .try_recv()
        .expect("expected rejected owner state");
    assert!(item._event.is_none());
    assert!(!item
        ._state
        .expect("expected rejected owner payload")
        .is_empty());
}

#[test]
fn routing_tree_full_bank_controls_previews_and_momentary_fx_run_through_rodio() {
    let (tx, rx) = event_queue();
    tx.send(EngineEvent::SetPreparedAudioConfig {
        generation: 0,
        config: full_bank_config(4, 0.8, None),
    })
    .unwrap();
    for slot in 0..INSTRUMENT_SLOT_COUNT {
        tx.send(EngineEvent::NoteOn {
            instrument_slot: slot as u8,
            note: if slot.is_multiple_of(2) { 60 } else { 36 },
            velocity: 100,
            duration_ms: 10_000,
            at: None,
        })
        .unwrap();
    }
    tx.send(EngineEvent::PreviewSample {
        instrument_slot: 1,
        generation: 0,
        buffer: sample_buffer(0.6),
        velocity: 100,
    })
    .unwrap();
    tx.send(EngineEvent::PreparedMomentaryFxStart {
        config: prepare_momentary_fx_start_with_epoch(
            "local-filter".into(),
            0,
            "filter_sweep".into(),
            BTreeMap::new(),
            MomentaryFxTarget::Instrument { index: 0 },
            RATE,
        )
        .unwrap(),
    })
    .unwrap();
    tx.send(EngineEvent::SetVoiceParam {
        instrument_slot: 0,
        generation: 0,
        param: VoiceParam::Synth(SynthParamId::AmpGainPct),
        value: 72.0,
    })
    .unwrap();
    tx.send(EngineEvent::SetVoiceParam {
        instrument_slot: 1,
        generation: 0,
        param: VoiceParam::SampleBank(SampleBankParamId::AmpGainPct),
        value: 65.0,
    })
    .unwrap();
    tx.send(EngineEvent::SetMasterVolume {
        generation: 0,
        volume_pct: 90.0,
    })
    .unwrap();
    tx.send(EngineEvent::SetInstrumentMixer {
        instrument_slot: 0,
        generation: 0,
        volume_pct: Some(80.0),
        pan_pos: Some(DEFAULT_PAN_POSITIONS / 2),
    })
    .unwrap();
    tx.send(EngineEvent::SetFxBusMixer {
        bus_index: 0,
        generation: 0,
        pan_pos: Some(DEFAULT_PAN_POSITIONS / 2),
        volume_pct: Some(90.0),
    })
    .unwrap();
    tx.send(EngineEvent::SetPreparedSampleBank {
        instrument_slot: 1,
        generation: 0,
        bank: sample_bank(0.5),
    })
    .unwrap();
    tx.send(EngineEvent::NoteOn {
        instrument_slot: 1,
        note: 36,
        velocity: 100,
        duration_ms: 10_000,
        at: None,
    })
    .unwrap();
    tx.send(EngineEvent::SetPreparedInstrumentOwner {
        instrument_slot: 2,
        generation: 0,
        config: prepare_instrument_slot_config(instrument("sampler", "fx_bus_1")),
        sample_bank: None,
    })
    .unwrap();
    tx.send(EngineEvent::SetPreparedFxBusSlot {
        bus_index: 0,
        slot_index: 0,
        generation: 0,
        config: prepare_fx_bus_slot("compressor".into(), BTreeMap::new(), RATE),
    })
    .unwrap();
    tx.send(EngineEvent::MomentaryFxUpdate(
        prepare_momentary_fx_update(
            0,
            "filter_sweep".into(),
            BTreeMap::from([("sweepOutMs".into(), json!(2.0))]),
            RATE,
        )
        .unwrap(),
    ))
    .unwrap();

    let (mut source, shutdown) = EngineSource::with_routing_tree_persistent_workers(
        rx,
        RATE,
        BLOCK_FRAMES,
        None,
        AutoStartLoads::RASPBERRY_LATENCY,
    )
    .unwrap();
    let (allocations, deallocations) = allocations_and_deallocations(|| {
        for _ in 0..BLOCK_FRAMES * 2 * 8 {
            let _ = source.next();
        }
    });
    assert_eq!((allocations, deallocations), (0, 0));
    assert_eq!(source.source_worker_health(), SourceWorkerHealth::Healthy);
    let profile = source.profile_snapshot();
    assert!(profile.active_synth_voices > 0);
    assert!(profile.active_sample_voices > 0);
    assert!(profile.active_preview_sample_voices > 0);
    assert_eq!(profile.active_momentary_fx, 1);
    assert!(profile.active_bus_fx_slots > 0);
    assert!(source.routing_tree_control_gate_calls > 0);

    tx.send(EngineEvent::SetPreparedAudioConfig {
        generation: 1,
        config: full_bank_config(1, 0.4, None),
    })
    .unwrap();
    tx.send(EngineEvent::NoteOn {
        instrument_slot: 0,
        note: 72,
        velocity: 110,
        duration_ms: 10_000,
        at: None,
    })
    .unwrap();
    let mut migrated_output = Vec::with_capacity(BLOCK_FRAMES * 2 * 3);
    for _ in 0..BLOCK_FRAMES * 2 * 3 {
        migrated_output.push(source.next().unwrap());
    }
    assert_eq!(source.source_worker_health(), SourceWorkerHealth::Healthy);
    assert!(migrated_output.iter().any(|sample| sample.abs() > 0.0001));

    drop(source);
    assert_eq!(shutdown.shutdown().joined_workers, 2);
}

#[test]
fn routing_tree_global_fx_type_changes_keep_the_workers_healthy() {
    let (tx, rx) = event_queue();
    let master = MasterFxConfig {
        slots: vec![FxBusSlotConfig::Kind("none".into())],
    };
    tx.send(EngineEvent::SetPreparedAudioConfig {
        generation: 0,
        config: full_bank_config(1, 0.5, Some(master)),
    })
    .unwrap();
    tx.send(EngineEvent::NoteOn {
        instrument_slot: 0,
        note: 60,
        velocity: 100,
        duration_ms: 10_000,
        at: None,
    })
    .unwrap();
    let (mut source, shutdown) = EngineSource::with_routing_tree_persistent_workers(
        rx,
        RATE,
        BLOCK_FRAMES,
        None,
        AutoStartLoads::RASPBERRY_LATENCY,
    )
    .unwrap();
    for _ in 0..BLOCK_FRAMES * 2 * 4 {
        let _ = source.next();
    }

    for (generation, kind) in [(1, "compressor"), (2, "eq")] {
        tx.send(EngineEvent::SetPreparedGlobalFxSlot {
            slot_index: 0,
            generation,
            config: prepare_global_fx_slot(kind.into(), BTreeMap::new()),
        })
        .unwrap();
        let output: Vec<f32> = (0..BLOCK_FRAMES * 2 * 4)
            .map(|_| source.next().unwrap())
            .collect();
        assert_eq!(
            source.source_worker_health(),
            SourceWorkerHealth::Healthy,
            "{kind}"
        );
        assert!(
            output[output.len() - BLOCK_FRAMES * 2..]
                .iter()
                .any(|sample| sample.abs() > 0.0001),
            "{kind}"
        );
    }

    drop(source);
    assert_eq!(shutdown.shutdown().joined_workers, 2);
}

fn full_bank_config(
    bus_count: usize,
    sample_value: f32,
    master: Option<MasterFxConfig>,
) -> realtime_engine::synth::PreparedAudioConfig {
    let instruments = InstrumentsConfig {
        instruments: (0..INSTRUMENT_SLOT_COUNT)
            .map(|slot| {
                let kind = if slot.is_multiple_of(2) {
                    "synth"
                } else {
                    "sampler"
                };
                instrument(kind, &format!("fx_bus_{}", (slot % bus_count) + 1))
            })
            .collect(),
        mixer: Some(MixerConfig {
            buses: (0..bus_count)
                .map(|_| FxBusConfig {
                    slots: vec![FxBusSlotConfig::Kind("reverb".into())],
                    ..FxBusConfig::default()
                })
                .collect(),
            master,
        }),
        pan_positions: DEFAULT_PAN_POSITIONS,
        master_volume: 100.0,
    };
    prepare_audio_config(
        instruments,
        Some(
            (0..INSTRUMENT_SLOT_COUNT)
                .map(|_| sample_bank(sample_value))
                .collect(),
        ),
        None,
        RATE,
    )
}

fn instrument(kind: &str, route: &str) -> InstrumentSlotConfig {
    InstrumentSlotConfig {
        fm: None,
        pluck: None,
        drum: None,
        kind: kind.into(),
        synth: default_synth_config(),
        mixer: Some(realtime_engine::synth::InstrumentMixerConfig {
            route: MixerRoute::from_wire_name(route).unwrap(),
            pan_pos: DEFAULT_PAN_POSITIONS / 2,
            volume: 100.0,
        }),
        vibrato: Default::default(),
        voicing: Default::default(),
    }
}

fn sample_bank(value: f32) -> SampleBankConfig {
    let mut bank = SampleBankConfig::default();
    bank.slots[0].buffer = Some(sample_buffer(value));
    bank
}

fn sample_buffer(value: f32) -> SampleBuffer {
    SampleBuffer {
        samples: vec![value; 4096].into(),
        channels: 1,
        sample_rate: RATE,
    }
}
