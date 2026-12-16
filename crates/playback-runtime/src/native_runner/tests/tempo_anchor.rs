use super::tempo_modulation::press_play;
use super::*;
use crate::protocol::TempoAnchor;

fn anchors(messages: &[RunnerMessage]) -> Vec<TempoAnchor> {
    messages
        .iter()
        .filter_map(|message| match message {
            RunnerMessage::TempoAnchor { anchor } => Some(*anchor),
            _ => None,
        })
        .collect()
}

/// The first full audio config reaches the engine the host built at startup, still at 120, with
/// the patch tempo.
#[test]
fn the_startup_engine_gets_the_patch_tempo_with_the_first_audio_config() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    assert!(runner.set_transport_bpm(90.0));
    runner.pending.tempo_anchor = None;
    let messages = runner.messages_with_snapshot().unwrap();
    assert_eq!(anchors(&messages), [TempoAnchor::Tempo { bpm: 90.0 }]);
}

/// A full audio config while playing gives the engine its tempo and leaves its pulse alone: the
/// next pulse sends no snap.
#[test]
fn a_full_audio_config_while_playing_sends_the_tempo_and_no_snap() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    let _ = press_play(&mut runner);
    let _ = internal_pulses(&mut runner, 1);
    let revision = runner.audio_revisions.revision.saturating_add(1);
    runner.enqueue_configuration_runtime_plan(
        crate::native_runner::ConfigurationRuntimePlan::FullRevisionedConfiguration { revision },
    );
    let bpm = runner.transport.bpm;
    assert_eq!(
        runner.pending.tempo_anchor,
        Some(TempoAnchor::Tempo { bpm })
    );
    assert_eq!(
        anchors(&internal_pulses(&mut runner, 1)),
        [TempoAnchor::Tempo { bpm }]
    );
}
