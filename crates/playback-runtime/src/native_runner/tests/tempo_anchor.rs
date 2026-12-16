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

/// At startup the loaded patch's tempo reaches the engine the host built, still at 120, with the
/// first full audio config.
#[test]
fn the_startup_engine_gets_the_patch_tempo() {
    let mut payload: Value = crate::pi_default_config();
    payload["runtimeConfig"]["transport"]["bpm"] = json!(90);
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.apply_config_payload(payload).unwrap();
    let messages = runner.messages_with_snapshot().unwrap();
    assert!(audio_commands(&messages)
        .iter()
        .any(|command| matches!(command, RuntimeAudioCommand::SetAudioConfig { .. })));
    assert_eq!(anchors(&messages), [TempoAnchor::Tempo { bpm: 90.0 }]);
}

/// A Voice Stealing edit while playing sends a full audio config; the engine gets its tempo with
/// it, and the next pulse snaps nothing.
#[test]
fn a_full_audio_config_while_playing_sends_the_tempo_and_no_snap() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    let _ = runner.messages_with_snapshot().unwrap();
    let _ = press_play(&mut runner);
    let _ = internal_pulses(&mut runner, 1);
    assert!(runner.menu.focus_item_key("sound.voiceStealingMode"));
    let mut messages = Vec::new();
    for input in [
        json!({ "type": "encoder_press", "id": "main" }),
        json!({ "type": "encoder_turn", "delta": 1, "id": "main" }),
        json!({ "type": "encoder_press", "id": "main" }),
    ] {
        messages.extend(device_input(&mut runner, input));
    }
    messages.extend(runner.messages_with_snapshot().unwrap());
    assert!(audio_commands(&messages)
        .iter()
        .any(|command| matches!(command, RuntimeAudioCommand::SetAudioConfig { .. })));
    let bpm = runner.transport.bpm;
    assert_eq!(anchors(&messages), [TempoAnchor::Tempo { bpm }]);
    assert_eq!(anchors(&internal_pulses(&mut runner, 1)), []);
}
