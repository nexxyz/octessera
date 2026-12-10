//! Polyphony is a System setting: System saves it, a patch load keeps it, and nothing maps it.

use super::audio_restart_persistence::{press, turn};
use super::*;

fn documents(runner: &NativeRunner) -> crate::SystemPatchDocuments {
    split_system_patch_documents(&runner.config_payload()).unwrap()
}

#[test]
fn a_polyphony_edit_saves_with_system_and_leaves_the_patch_clean() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    assert!(runner.menu.focus_item_key("sound.voiceStealingMode"));
    press(&mut runner);
    turn(&mut runner, 1);
    let saved = press(&mut runner);

    assert_ne!(runner.voice_stealing_mode, VoiceStealingMode::AutoBalanced);
    assert!(!runner.config_dirty);
    assert!(saved.iter().any(|message| matches!(message,
        RunnerMessage::PlatformEffects { effects }
            if effects.iter().any(|effect| matches!(effect,
                RuntimePlatformEffect::StoreSaveSystem { payload }
                    if payload["runtimeConfig"]["sound"]["voiceStealingMode"]
                        == runner.voice_stealing_mode.wire_name()))
    )));
    assert!(documents(&runner).patch["runtimeConfig"]["sound"]
        .get("voiceStealingMode")
        .is_none());
}

#[test]
fn a_patch_saved_with_polyphony_loads_and_keeps_the_system_value() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    let mut old_patch = documents(&runner).patch;
    old_patch["runtimeConfig"]["sound"]["voiceStealingMode"] = json!("fixed12");
    runner.voice_stealing_mode = VoiceStealingMode::AutoHard;

    runner
        .apply_patch_payload_preserving_device(old_patch)
        .unwrap();

    assert_eq!(runner.voice_stealing_mode, VoiceStealingMode::AutoHard);
}

#[test]
fn a_system_saved_without_polyphony_loads_at_auto_balanced() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.voice_stealing_mode = VoiceStealingMode::Fixed12;
    let mut old = documents(&runner);
    old.system["runtimeConfig"]["sound"]
        .as_object_mut()
        .unwrap()
        .remove("voiceStealingMode");

    let full = compose_system_patch_documents(&old.system, &old.patch).unwrap();
    runner.apply_config_payload(full).unwrap();

    assert_eq!(runner.voice_stealing_mode, VoiceStealingMode::AutoBalanced);
}

#[test]
fn no_picker_offers_polyphony_and_a_saved_mapping_on_it_loads_cleared() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    assert!(runner
        .menu
        .item_for_key("midiCc.0.target.sound.voiceStealingMode")
        .is_none());
    let payload = config_with(
        &runner,
        json!({ "runtimeConfig": { "xy": { "x": {
            "key": "sound.voiceStealingMode",
            "kind": "enum",
            "options": ["fixed12", "fixed16"],
            "invert": false
        } } } }),
    );
    runner.apply_config_payload(payload).unwrap();
    assert_eq!(runner.xy.x_binding, None);
}
