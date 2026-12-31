use super::super::source_worker::test_fixtures::sample_engine_with_shared_buffer;
use super::super::*;
use crate::synth::types::{default_synth_config, DEFAULT_PAN_POSITIONS};
use crate::synth::{MomentaryFxTarget, SampleBuffer};
use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

#[test]
fn routing_tree_completed_preview_and_momentary_payloads_retire_with_fifo_owners() {
    let samples: Arc<[f32]> = Arc::from(vec![0.25]);
    let mut engine = retirement_engine();
    drop(engine.preview_sample(SampleBuffer {
        samples: Arc::clone(&samples),
        channels: 1,
        sample_rate: 44_100,
    }));
    engine.momentary_fx_start(
        "retiring".into(),
        "stutter".into(),
        BTreeMap::new(),
        MomentaryFxTarget::Instrument { index: 0 },
    );
    engine.momentary_fx[0].releasing = true;
    engine.momentary_fx[0].voice.release();
    let (lifecycle, runtime) =
        SourceWorkerLifecycle::start_routing_tree_prewarmed(&mut engine, 128)
            .expect("routing-tree runtime");
    let owners = runtime.take_home_owners_for_test().expect("worker owners");
    let retired_preview = owners
        .iter()
        .filter_map(|owner| owner.routing_tree.as_ref())
        .flat_map(|owner| owner.retired_preview_samples.iter())
        .flatten()
        .count();
    let retired_momentary = owners
        .iter()
        .filter_map(|owner| owner.routing_tree.as_ref())
        .flat_map(|owner| owner.retired_momentary_fx.iter())
        .flatten()
        .count();
    assert_eq!(retired_preview, 1);
    assert_eq!(retired_momentary, 1);
    runtime.return_home_owners_for_test(owners);
    drop(runtime);
    let report = lifecycle.shutdown();
    assert_eq!(report.joined_workers, 2);
    assert_eq!(report.destroyed_owner_count, 2);
    assert_eq!(Arc::strong_count(&samples), 1);
}

#[test]
fn routing_tree_no_control_preserves_nonempty_sample_preview_refs_and_owners() {
    let samples: Arc<[f32]> = Arc::from(vec![0.25; 16_384]);
    let mut engine = sample_engine_with_shared_buffer(Arc::clone(&samples));
    engine.note_on(0, 36, 100, 5_000);
    drop(engine.preview_sample(SampleBuffer {
        samples: Arc::clone(&samples),
        channels: 1,
        sample_rate: 48_000,
    }));
    let (lifecycle, mut runtime) =
        SourceWorkerLifecycle::start_routing_tree_prewarmed(&mut engine, 128)
            .expect("routing-tree runtime");
    runtime.set_deadline_for_test(Duration::from_secs(1));
    let initial_owners = runtime.home_owner_identities_for_test();
    let initial_refs = Arc::strong_count(&samples);
    let mut left = Vec::new();
    let mut right = Vec::new();
    let mut out = Vec::new();
    assert_eq!(
        engine.render_interleaved_block_with_source_runtime(
            &mut runtime,
            128,
            &mut left,
            &mut right,
            &mut out,
        ),
        SourceWorkerRenderDisposition::Fresh
    );
    assert!(runtime.collect_wait_for_test(&mut engine));
    assert_eq!(runtime.home_owner_identities_for_test(), initial_owners);
    assert_eq!(Arc::strong_count(&samples), initial_refs);
    assert_eq!(engine.profile_snapshot().active_sample_voices, 1);
    assert_eq!(engine.profile_snapshot().active_preview_sample_voices, 1);
    assert!(out.iter().any(|sample| sample.abs() > 0.0));
    drop(runtime);
    let report = lifecycle.shutdown();
    assert_eq!(report.joined_workers, 2);
    assert!(Arc::strong_count(&samples) < initial_refs);
}

fn retirement_engine() -> SynthEngine {
    let mut engine = SynthEngine::new(44_100);
    engine.set_instruments(InstrumentsConfig {
        instruments: vec![InstrumentSlotConfig {
            fm: None,
            pluck: None,
            drum: None,
            kind: "sampler".into(),
            synth: default_synth_config(),
            mixer: None,
            vibrato: Default::default(),
            voicing: Default::default(),
        }],
        mixer: None,
        pan_positions: DEFAULT_PAN_POSITIONS,
        master_volume: 100.0,
    });
    engine
}

fn second_worker_sample_buffers(runtime: &SourceWorkerRuntime) -> usize {
    let owners = runtime.take_home_owners_for_test().expect("worker owners");
    let held = owners[1]
        .routing_tree
        .as_ref()
        .and_then(|routing| routing.source_bank.as_ref())
        .map_or(0, |bank| {
            bank.sample
                .iter()
                .filter(|voice| voice.buffer.is_some())
                .count()
        });
    runtime.return_home_owners_for_test(owners);
    held
}

/// A routing tree whose second worker holds one finished sample voice that still has `samples`,
/// with nothing retired yet.
fn finished_second_worker_sample(
    samples: &Arc<[f32]>,
) -> (SynthEngine, SourceWorkerLifecycle, SourceWorkerRuntime) {
    let mut engine = SynthEngine::new(48_000);
    engine.set_instruments(InstrumentsConfig {
        instruments: (0..INSTRUMENT_SLOT_COUNT)
            .map(|_| InstrumentSlotConfig {
                fm: None,
                pluck: None,
                drum: None,
                kind: "sampler".into(),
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
    let mut bank = SampleBankConfig::default();
    bank.slots[0].buffer = Some(SampleBuffer {
        samples: Arc::clone(samples),
        channels: 1,
        sample_rate: 48_000,
    });
    drop(engine.set_sample_banks(vec![bank; INSTRUMENT_SLOT_COUNT]));
    let (lifecycle, mut runtime) =
        SourceWorkerLifecycle::start_routing_tree_prewarmed(&mut engine, 128)
            .expect("routing-tree runtime");
    runtime.set_deadline_for_test(Duration::from_secs(1));
    let slot = (0..INSTRUMENT_SLOT_COUNT)
        .find(|slot| {
            engine
                .routing_tree_assignment()
                .and_then(|assignment| assignment.worker_for_slot(*slot))
                == Some(1)
        })
        .expect("a slot on the second worker");
    assert!(runtime
        .with_controls_ready(&mut engine, |engine| engine
            .note_on(slot as u8, 36, 100, 5_000))
        .is_some());
    let (mut left, mut right, mut out) = (Vec::new(), Vec::new(), Vec::new());
    for _ in 0..2 {
        engine.render_interleaved_block_with_source_runtime(
            &mut runtime,
            128,
            &mut left,
            &mut right,
            &mut out,
        );
        assert!(runtime.collect_wait_for_test(&mut engine));
    }
    assert_eq!(second_worker_sample_buffers(&runtime), 1);
    let _ = engine.take_pending_render_retired();
    (engine, lifecycle, runtime)
}

#[test]
fn routing_tree_finished_second_worker_sample_buffer_goes_to_retirement_at_the_next_gate() {
    let samples: Arc<[f32]> = Arc::from(vec![0.25; 32]);
    let (mut engine, lifecycle, mut runtime) = finished_second_worker_sample(&samples);

    assert!(runtime.with_controls_ready(&mut engine, |_| ()).is_some());

    assert_eq!(second_worker_sample_buffers(&runtime), 0);
    let retired = engine.take_pending_render_retired();
    assert_eq!(retired.sample_voices.len(), 1);
    assert!(Arc::ptr_eq(
        retired.sample_voices.get(0).expect("retired buffer"),
        &samples
    ));
    drop(retired);
    drop(runtime);
    let report = lifecycle.shutdown();
    assert_eq!(report.joined_workers, 2);
}

#[test]
fn routing_tree_finished_sample_buffer_stays_in_its_lane_while_retirement_is_full() {
    let samples: Arc<[f32]> = Arc::from(vec![0.25; 32]);
    let (mut engine, lifecycle, mut runtime) = finished_second_worker_sample(&samples);
    let filler: Arc<[f32]> = Arc::from(vec![0.5; 4]);
    while !engine.pending_render_retired.sample_voices.is_full() {
        let mut voice = SampleVoice::off();
        voice.buffer = Some(SampleBuffer {
            samples: Arc::clone(&filler),
            channels: 1,
            sample_rate: 48_000,
        });
        assert!(engine.pending_render_retired.sample_voices.push(&mut voice));
    }
    let held_refs = Arc::strong_count(&samples);

    assert!(runtime.with_controls_ready(&mut engine, |_| ()).is_some());

    assert_eq!(second_worker_sample_buffers(&runtime), 1);
    assert_eq!(Arc::strong_count(&samples), held_refs);
    drop(engine.take_pending_render_retired());
    assert!(runtime.with_controls_ready(&mut engine, |_| ()).is_some());
    assert_eq!(second_worker_sample_buffers(&runtime), 0);
    let retired = engine.take_pending_render_retired();
    assert!(Arc::ptr_eq(
        retired.sample_voices.get(0).expect("retired buffer"),
        &samples
    ));
    drop(retired);
    drop(runtime);
    let report = lifecycle.shutdown();
    assert_eq!(report.joined_workers, 2);
}
