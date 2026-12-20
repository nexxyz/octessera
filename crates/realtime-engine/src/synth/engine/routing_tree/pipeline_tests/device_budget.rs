//! Capacity's device budget: a cut made while the routing-tree workers hold the voices fades the
//! excess in the next controls window, without waiting for a note.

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
    runtime.set_deadline_for_test(Duration::from_secs(1));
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
