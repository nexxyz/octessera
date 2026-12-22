//! CPU Guard is a System setting: System saves it, a patch load keeps it, and nothing maps it.
//! Off turns off the load protection, so the row asks before it switches to Off.

use super::audio_restart_persistence::{press, turn};
use super::*;

fn documents(runner: &NativeRunner) -> crate::SystemPatchDocuments {
    split_system_patch_documents(&runner.config_payload()).unwrap()
}

#[test]
fn a_cpu_guard_edit_saves_with_system_and_leaves_the_patch_clean() {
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
fn a_patch_saved_with_cpu_guard_loads_and_keeps_the_system_value() {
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
fn a_system_saved_without_cpu_guard_loads_at_auto_balanced() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.voice_stealing_mode = VoiceStealingMode::Fixed32;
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
fn no_picker_offers_cpu_guard_and_a_saved_mapping_on_it_loads_cleared() {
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

fn saved_system_modes(messages: &[RunnerMessage]) -> Vec<Value> {
    messages
        .iter()
        .filter_map(|message| match message {
            RunnerMessage::PlatformEffects { effects } => Some(effects),
            _ => None,
        })
        .flatten()
        .filter_map(|effect| match effect {
            RuntimePlatformEffect::StoreSaveSystem { payload } => {
                Some(payload["runtimeConfig"]["sound"]["voiceStealingMode"].clone())
            }
            _ => None,
        })
        .collect()
}

/// Turns the CPU Guard row from Medium to Off and commits it: the row asks first.
fn choose_none(runner: &mut NativeRunner) -> Vec<RunnerMessage> {
    assert!(runner.menu.focus_item_key("sound.voiceStealingMode"));
    press(runner);
    turn(runner, 2);
    assert_eq!(runner.voice_stealing_mode, VoiceStealingMode::AutoBalanced);
    let messages = press(runner);
    let dialog = runner
        .display
        .confirm_dialog
        .as_ref()
        .expect("None asks first");
    assert_eq!(dialog.title, "Confirm Off");
    assert_eq!(dialog.options, ["Cancel", "Confirm"]);
    assert_eq!(
        runner
            .menu
            .value_for_key("sound.voiceStealingMode")
            .as_deref(),
        Some("auto-balanced")
    );
    assert_eq!(runner.voice_stealing_mode, VoiceStealingMode::AutoBalanced);
    messages
}

#[test]
fn choosing_none_asks_and_cancel_keeps_the_previous_mode() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    let asked = choose_none(&mut runner);
    assert!(saved_system_modes(&asked).is_empty());

    let canceled = press(&mut runner);
    assert!(runner.display.confirm_dialog.is_none());
    assert_eq!(runner.voice_stealing_mode, VoiceStealingMode::AutoBalanced);
    assert_eq!(
        runner
            .menu
            .value_for_key("sound.voiceStealingMode")
            .as_deref(),
        Some("auto-balanced")
    );
    assert!(saved_system_modes(&canceled).is_empty());
}

#[test]
fn cancel_after_turning_to_off_a_detent_at_a_time_keeps_the_mode_the_edit_began_with() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    assert!(runner.menu.focus_item_key("sound.voiceStealingMode"));
    let mut messages = press(&mut runner);
    messages.extend(turn(&mut runner, 1));
    assert_eq!(runner.voice_stealing_mode, VoiceStealingMode::AutoHard);
    messages.extend(turn(&mut runner, 1));
    messages.extend(press(&mut runner));
    assert_eq!(
        runner
            .display
            .confirm_dialog
            .as_ref()
            .map(|dialog| dialog.title.as_str()),
        Some("Confirm Off")
    );
    assert_eq!(runner.voice_stealing_mode, VoiceStealingMode::AutoBalanced);
    messages.extend(press(&mut runner));

    assert!(runner.display.confirm_dialog.is_none());
    assert_eq!(runner.voice_stealing_mode, VoiceStealingMode::AutoBalanced);
    assert_eq!(
        runner
            .menu
            .value_for_key("sound.voiceStealingMode")
            .as_deref(),
        Some("auto-balanced")
    );
    assert!(saved_system_modes(&messages).is_empty());
    assert_eq!(
        documents(&runner).system["runtimeConfig"]["sound"]["voiceStealingMode"],
        json!("auto-balanced")
    );
}

#[test]
fn an_edit_that_began_at_off_and_comes_back_to_it_asks_nothing() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    choose_none(&mut runner);
    turn(&mut runner, 1);
    press(&mut runner);
    assert_eq!(runner.voice_stealing_mode, VoiceStealingMode::None);

    let mut messages = press(&mut runner);
    messages.extend(turn(&mut runner, -1));
    assert_eq!(runner.voice_stealing_mode, VoiceStealingMode::AutoHard);
    messages.extend(turn(&mut runner, 1));
    messages.extend(press(&mut runner));

    assert!(runner.display.confirm_dialog.is_none());
    assert_eq!(runner.voice_stealing_mode, VoiceStealingMode::None);
    assert!(saved_system_modes(&messages).is_empty());
}

#[test]
fn confirming_none_plays_it_and_saves_it_with_system() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    choose_none(&mut runner);
    turn(&mut runner, 1);
    let confirmed = press(&mut runner);

    assert!(runner.display.confirm_dialog.is_none());
    assert_eq!(runner.voice_stealing_mode, VoiceStealingMode::None);
    assert_eq!(
        runner
            .menu
            .value_for_key("sound.voiceStealingMode")
            .as_deref(),
        Some("none")
    );
    assert_eq!(saved_system_modes(&confirmed), [json!("none")]);

    press(&mut runner);
    turn(&mut runner, -1);
    let left = press(&mut runner);
    assert!(
        runner.display.confirm_dialog.is_none(),
        "leaving None asks nothing"
    );
    assert_eq!(runner.voice_stealing_mode, VoiceStealingMode::AutoHard);
    assert_eq!(saved_system_modes(&left), [json!("auto-hard")]);
}

#[test]
fn a_system_saved_with_the_old_fixed_12_or_16_loads_at_32_voices() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    for old_mode in ["fixed12", "fixed16"] {
        let mut saved = documents(&runner);
        saved.system["runtimeConfig"]["sound"]["voiceStealingMode"] = json!(old_mode);
        let full = compose_system_patch_documents(&saved.system, &saved.patch).unwrap();
        runner.apply_config_payload(full).unwrap();

        assert_eq!(runner.voice_stealing_mode, VoiceStealingMode::Fixed32);
        assert_eq!(
            documents(&runner).system["runtimeConfig"]["sound"]["voiceStealingMode"],
            json!("fixed32")
        );
    }
}

#[test]
fn a_system_saved_with_none_loads_it_without_asking() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    let mut saved = documents(&runner);
    saved.system["runtimeConfig"]["sound"]["voiceStealingMode"] = json!("none");
    let full = compose_system_patch_documents(&saved.system, &saved.patch).unwrap();
    runner.apply_config_payload(full).unwrap();

    assert_eq!(runner.voice_stealing_mode, VoiceStealingMode::None);
    assert!(runner.display.confirm_dialog.is_none());
}

fn audio_configs(messages: &[RunnerMessage]) -> Vec<Value> {
    messages
        .iter()
        .filter_map(|message| match message {
            RunnerMessage::AudioCommands { commands } => Some(commands),
            _ => None,
        })
        .flatten()
        .filter_map(|command| match command {
            RuntimeAudioCommand::SetAudioConfig { config, .. } => Some(config.clone()),
            _ => None,
        })
        .collect()
}

/// Hands the engine a full audio config as the audio prep worker does.
fn apply_audio_config(engine: &mut realtime_engine::synth::SynthEngine, config: &Value) {
    let parsed = realtime_engine::synth::normalize_audio_config(config).unwrap();
    drop(
        engine.apply_prepared_audio_config(realtime_engine::synth::prepare_audio_config(
            parsed.instruments_config(),
            None,
            parsed.voice_stealing_mode,
            realtime_engine::synth::DEFAULT_AUDIO_SAMPLE_RATE,
        )),
    );
}

fn overload(engine: &mut realtime_engine::synth::SynthEngine) -> usize {
    for _ in 0..40 {
        engine.set_runtime_load_ratio(2.0);
    }
    engine.audio_load_status().voice_budget
}

#[test]
fn a_cpu_guard_edit_starts_the_engines_auto_budget_from_the_whole_pool_and_a_same_mode_config_keeps_it(
) {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    let mut engine =
        realtime_engine::synth::SynthEngine::new(realtime_engine::synth::DEFAULT_AUDIO_SAMPLE_RATE);
    let pool = engine.audio_load_status().voice_budget;
    let cut = overload(&mut engine);
    assert!(cut < pool);

    assert!(runner.menu.focus_item_key("sound.voiceStealingMode"));
    press(&mut runner);
    let mut messages = turn(&mut runner, 1);
    messages.extend(press(&mut runner));
    let configs = audio_configs(&messages);
    assert_eq!(runner.voice_stealing_mode, VoiceStealingMode::AutoHard);
    let config = configs
        .last()
        .expect("the edit sends the engine its audio config");
    assert_eq!(config["voiceStealingMode"], json!("auto-hard"));

    apply_audio_config(&mut engine, config);
    assert_eq!(engine.audio_load_status().voice_budget, pool);

    let cut = overload(&mut engine);
    apply_audio_config(&mut engine, config);
    assert_eq!(engine.audio_load_status().voice_budget, cut);
}
