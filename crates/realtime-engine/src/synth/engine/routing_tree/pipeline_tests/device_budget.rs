//! Capacity's device budget: a cut made while the routing-tree workers hold the voices, by a load
//! rise or by a missed quantum alone, fades the excess in the next controls window, without
//! waiting for a note, and the voices already fading do not keep reopening it.

use super::*;
use crate::synth::GlideUnisonParamId;

#[test]
fn a_load_rise_over_held_notes_fades_the_excess_in_the_next_controls_window() {
    let mut engine = SynthEngine::new(44_100);
    engine.set_instruments(bus_config_with_reverb());
    engine.set_glide_unison_param(0, GlideUnisonParamId::MaxVoices, 24.0);
    for note in 0..24 {
        engine.note_on(0, 40 + note, 100, 60_000);
    }
    let (lifecycle, mut runtime) =
        SourceWorkerLifecycle::start_routing_tree_prewarmed(&mut engine, 128)
            .expect("routing-tree runtime");
    runtime.set_deadline_for_test(crate::test_hang_guard::TEST_HANG_GUARD);
    for _ in 0..2 {
        assert_eq!(
            render_block(&mut engine, &mut runtime),
            SourceWorkerRenderDisposition::Fresh
        );
    }
    assert_eq!(engine.audio_load_status().sounding_voices, 24);

    engine.set_runtime_load_ratio(2.0);
    engine.set_runtime_load_ratio(2.0);
    assert_eq!(
        engine.audio_load_status().voice_budget,
        super::super::super::auto_voice_budget::AUTO_VOICE_FLOOR
    );
    for _ in 0..10 {
        assert_eq!(
            render_block(&mut engine, &mut runtime),
            SourceWorkerRenderDisposition::Fresh
        );
    }
    let status = engine.audio_load_status();
    assert_eq!(status.sounding_voices, status.voice_budget);
    assert!(!engine.take_routing_tree_rejection());
    shutdown(lifecycle, runtime);
}

fn held_24_on_workers(
    engine: &mut SynthEngine,
) -> (
    SourceWorkerLifecycle,
    super::super::super::SourceWorkerRuntime,
) {
    engine.set_instruments(bus_config_with_reverb());
    engine.set_glide_unison_param(0, GlideUnisonParamId::MaxVoices, 24.0);
    for note in 0..24 {
        engine.note_on(0, 40 + note, 100, 60_000);
    }
    let (lifecycle, mut runtime) = SourceWorkerLifecycle::start_routing_tree_prewarmed(engine, 128)
        .expect("routing-tree runtime");
    runtime.set_deadline_for_test(crate::test_hang_guard::TEST_HANG_GUARD);
    for _ in 0..2 {
        assert_eq!(
            render_block(engine, &mut runtime),
            SourceWorkerRenderDisposition::Fresh
        );
    }
    (lifecycle, runtime)
}

#[test]
fn a_missed_quantum_alone_cuts_the_held_voices_in_the_next_controls_window() {
    let mut engine = SynthEngine::new(44_100);
    let (lifecycle, mut runtime) = held_24_on_workers(&mut engine);
    engine.observe_worker_utilization(300_000);
    engine.note_audio_miss();
    assert_eq!(engine.audio_load_status().voice_budget, 21);
    assert_eq!(
        render_block(&mut engine, &mut runtime),
        SourceWorkerRenderDisposition::Fresh
    );
    assert_eq!(engine.audio_load_status().audio_misses, 1);
    assert!(!engine.device_budget_overrun, "fading voices do not count");
    for _ in 0..10 {
        render_block(&mut engine, &mut runtime);
    }
    assert_eq!(engine.audio_load_status().sounding_voices, 21);
    shutdown(lifecycle, runtime);
}

#[test]
fn a_worker_load_rise_over_held_notes_cuts_without_a_note_on() {
    let mut engine = SynthEngine::new(44_100);
    let (lifecycle, mut runtime) = held_24_on_workers(&mut engine);
    engine.observe_worker_utilization(950_000);
    engine.set_runtime_load_ratio(0.1);
    engine.set_runtime_load_ratio(0.1);
    let budget = engine.audio_load_status().voice_budget;
    assert!(budget < 24, "{budget}");
    for _ in 0..10 {
        render_block(&mut engine, &mut runtime);
    }
    assert_eq!(engine.audio_load_status().sounding_voices, budget);
    shutdown(lifecycle, runtime);
}
