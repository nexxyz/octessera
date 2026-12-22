use super::super::{split_system_patch_documents, NativeRunnerConfig};
use super::*;
use crate::{
    HostMessage, RunnerMessage, RuntimeDispatchInput, RuntimePresentationMetrics,
    RuntimeStoreResult,
};
use device::{audio_configs, device, Device};
use serde_json::json;
use std::time::{Duration, Instant};

mod device;

#[test]
fn the_first_auto_cut_after_a_patch_load_pops_up_once_until_the_next_load() {
    let mut device = device();
    assert_eq!(
        device.runner.voice_stealing_mode,
        VoiceStealingMode::AutoBalanced
    );
    device.report(0);
    assert_eq!(device.popup_text(), None);

    device.report(1);
    assert_eq!(
        device.popup_text().as_deref(),
        Some(AUDIO_OVERLOAD_TEXT),
        "the popup wraps the whole text"
    );
    let snapshot = crate::native_runner::tests::snapshot_from(
        &device.runner.messages_with_snapshot().unwrap(),
    );
    assert_eq!(snapshot["display"]["title"], AUDIO_OVERLOAD_TITLE);

    device.press_main();
    assert_eq!(device.runner.display.help_popup, None);
    device.report(2);
    device.report(3);
    assert_eq!(device.popup_text(), None, "no second popup for this patch");

    device.load_patch();
    device.settle();
    device.report(3);
    assert_eq!(
        device.popup_text(),
        None,
        "an unchanged count is no new cut"
    );
    device.report(4);
    assert_eq!(device.popup_text().as_deref(), Some(AUDIO_OVERLOAD_TEXT));
}

#[test]
fn at_strong_the_popup_points_to_max_voices_and_a_cpu_guard_change_rearms_it() {
    let mut device = device();
    device.report(1);
    device.press_main();

    device.pick("sound.voiceStealingMode", 1);
    assert_eq!(
        device.runner.voice_stealing_mode,
        VoiceStealingMode::AutoHard
    );
    device.settle();
    device.report(1);
    assert_eq!(
        device.popup_text().as_deref(),
        Some(AUDIO_OVERLOAD_STRONG_TEXT)
    );
}

#[test]
fn a_perf_mode_change_rearms_the_popup() {
    let mut device = Device::new(NativeRunnerConfig {
        audio_optimization_capacity_available: true,
        jack_audio_required: true,
        ..NativeRunnerConfig::default()
    });
    device.report(1);
    device.press_main();
    device.report(2);
    assert_eq!(device.popup_text(), None);

    assert_eq!(
        device
            .runner
            .apply_audio_optimization_menu_value("capacity"),
        (true, true)
    );
    device.settle();
    device.report(3);
    assert_eq!(device.popup_text().as_deref(), Some(AUDIO_OVERLOAD_TEXT));
}

#[test]
fn a_system_load_rearms_the_popup_only_when_it_changes_cpu_guard_or_perf_mode() {
    let mut device = Device::new(NativeRunnerConfig {
        audio_optimization_capacity_available: true,
        jack_audio_required: true,
        ..NativeRunnerConfig::default()
    });
    device.report(1);
    device.press_main();
    let mut system = split_system_patch_documents(&device.runner.config_payload())
        .unwrap()
        .system;
    let mut load_system = |device: &mut Device, edit: fn(&mut serde_json::Value)| {
        edit(&mut system["runtimeConfig"]["sound"]);
        device
            .runner
            .apply_system_document_preserving_patch(&system)
            .unwrap();
    };

    load_system(&mut device, |_| {});
    device.settle();
    device.report(2);
    assert_eq!(device.popup_text(), None, "the same System");

    load_system(&mut device, |sound| {
        sound["voiceStealingMode"] = json!("auto-hard");
    });
    device.settle();
    device.report(1);
    assert_eq!(
        device.popup_text().as_deref(),
        Some(AUDIO_OVERLOAD_STRONG_TEXT)
    );
    device.press_main();

    load_system(&mut device, |sound| {
        sound["optimizeFor"] = json!("capacity")
    });
    device.settle();
    device.report(2);
    assert_eq!(
        device.popup_text().as_deref(),
        Some(AUDIO_OVERLOAD_STRONG_TEXT)
    );
}

#[test]
fn a_new_engine_counting_from_zero_pops_up_only_once_it_cuts() {
    let mut device = device();
    device.report(5);
    device.press_main();
    device.load_patch();
    device.settle();

    device.report(0);
    assert_eq!(device.popup_text(), None, "a restart to 0 is no cut");
    device.report(1);
    assert_eq!(device.popup_text().as_deref(), Some(AUDIO_OVERLOAD_TEXT));
}

#[test]
fn a_miss_of_the_old_sound_reported_after_a_sound_changing_load_does_not_pop_up() {
    let mut device = device();
    device.report(1);
    device.press_main();
    device.load_patch_with(|patch| {
        patch["runtimeConfig"]["instruments"][0]["synth"]["amp"]["gainPct"] = json!(71);
    });
    device.runtime_takes_rearm();
    device.report(2);
    assert_eq!(
        device.popup_text(),
        None,
        "the engine still plays the old sound"
    );

    device.engine_takes_queued_configs();
    device.report(0);
    assert_eq!(device.popup_text(), None);
    device.report(1);
    assert_eq!(device.popup_text().as_deref(), Some(AUDIO_OVERLOAD_TEXT));
}

#[test]
fn a_sound_changing_load_closes_the_old_sounds_notice_that_came_in_the_same_turn() {
    let mut device = device();
    device.report(1);
    assert_eq!(device.popup_text().as_deref(), Some(AUDIO_OVERLOAD_TEXT));
    device.load_patch_with(|patch| {
        patch["runtimeConfig"]["instruments"][0]["synth"]["amp"]["gainPct"] = json!(71);
    });
    assert_eq!(device.popup_text(), None);
    device.settle();
    device.report(1);
    assert_eq!(device.popup_text().as_deref(), Some(AUDIO_OVERLOAD_TEXT));
}

#[test]
fn after_the_popup_further_misses_send_the_runner_nothing_until_the_next_rearm() {
    let mut device = device();
    assert_eq!(device.report(1), 1);
    assert_eq!(device.report(2), 0);
    assert_eq!(device.report(3), 0);
    device.press_main();
    device.load_patch();
    device.settle();
    assert_eq!(device.report(4), 1);
    assert_eq!(device.popup_text().as_deref(), Some(AUDIO_OVERLOAD_TEXT));
}

#[test]
fn a_cpu_guard_change_and_back_that_the_engine_takes_as_one_config_still_pops_up() {
    let mut device = device();
    device.report(1);
    device.press_main();
    device.pick("sound.voiceStealingMode", 1);
    device.pick("sound.voiceStealingMode", -1);
    assert_eq!(
        device.runner.voice_stealing_mode,
        VoiceStealingMode::AutoBalanced
    );
    device.runtime_takes_rearm();
    device.engine_takes_the_last_queued_config();
    device.report(0);
    assert_eq!(device.popup_text(), None);
    device.report(1);
    assert_eq!(device.popup_text().as_deref(), Some(AUDIO_OVERLOAD_TEXT));
}

#[test]
fn a_config_that_fails_to_prepare_rearms_for_what_plays_now() {
    let mut device = device();
    device.report(1);
    device.press_main();
    device.pick("sound.voiceStealingMode", 1);
    device.runtime_takes_rearm();
    device.report(2);
    device.prep_fails_the_queued_configs();
    device.report(2);
    assert_eq!(
        device.popup_text(),
        None,
        "the misses seen by then are dropped"
    );
    device.report(3);
    assert_eq!(
        device.popup_text().as_deref(),
        Some(AUDIO_OVERLOAD_STRONG_TEXT)
    );
}

#[test]
fn a_config_the_host_refuses_rearms_for_what_plays_now() {
    let mut device = device();
    device.report(1);
    device.host.refuse_audio_configs = true;
    device.press_main();
    device.pick_through_the_runtime("sound.voiceStealingMode", 1);
    device.runtime_takes_rearm();
    assert_eq!(
        device.runner.voice_stealing_mode,
        VoiceStealingMode::AutoHard
    );
    assert!(device.host.audio_config_at.is_empty());
    device.report(1);
    assert_eq!(
        device.popup_text(),
        None,
        "the misses seen by then are dropped"
    );
    device.report(2);
    assert_eq!(
        device.popup_text().as_deref(),
        Some(AUDIO_OVERLOAD_STRONG_TEXT)
    );
}

#[test]
fn a_new_engine_ends_the_wait_for_the_epoch_its_old_one_never_took() {
    let mut device = device();
    device.press_main();
    device.pick("sound.voiceStealingMode", 1);
    device.settle();
    device.report(0);
    device.pick("sound.voiceStealingMode", -1);
    device.runtime_takes_rearm();
    device.report(2);
    device.engine_restarts();
    device.report(0);
    assert_eq!(device.popup_text(), None);
    device.report(1);
    assert_eq!(device.popup_text().as_deref(), Some(AUDIO_OVERLOAD_TEXT));
}

#[test]
fn fixed_caps_and_off_say_once_that_cpu_guard_would_cut() {
    for mode in [
        VoiceStealingMode::Fixed32,
        VoiceStealingMode::Fixed64,
        VoiceStealingMode::None,
    ] {
        let mut device = device();
        device.runner.voice_stealing_mode = mode;
        device.report(1);
        assert_eq!(
            device.popup_text().as_deref(),
            Some(AUDIO_OVERLOAD_UNGUARDED_TEXT),
            "{mode:?}"
        );
        device.press_main();
        device.report(0);
        device.report(2);
        assert_eq!(device.popup_text(), None, "{mode:?}");
    }
}

#[test]
fn a_cut_while_the_transport_plays_pops_up_on_the_next_advance() {
    let mut device = device();
    let metrics = RuntimePresentationMetrics {
        audio_misses: 1,
        ..Default::default()
    };
    assert!(device
        .runtime
        .update_native_presentation_metrics(metrics, Instant::now()));
    assert_eq!(device.popup_text(), None);

    device
        .runtime
        .advance_duration_with_output(
            Duration::from_millis(1),
            &mut device.runner,
            &mut device.host,
        )
        .unwrap();
    assert_eq!(device.popup_text().as_deref(), Some(AUDIO_OVERLOAD_TEXT));
    assert!(!device
        .runtime
        .update_native_presentation_metrics(metrics, Instant::now()));
}

#[test]
fn a_miss_seen_before_a_patch_load_does_not_pop_up_after_it() {
    let mut device = device();
    let metrics = |audio_misses| RuntimePresentationMetrics {
        audio_misses,
        ..Default::default()
    };
    assert!(device
        .runtime
        .update_native_presentation_metrics(metrics(1), Instant::now()));
    device.load_patch();
    let advance = |device: &mut Device| {
        device
            .runtime
            .advance_duration_with_output(
                Duration::from_millis(1),
                &mut device.runner,
                &mut device.host,
            )
            .unwrap();
    };
    advance(&mut device);
    assert_eq!(device.popup_text(), None);

    device
        .runtime
        .update_native_presentation_metrics(metrics(2), Instant::now());
    advance(&mut device);
    assert_eq!(device.popup_text().as_deref(), Some(AUDIO_OVERLOAD_TEXT));
}

#[test]
fn a_miss_right_after_a_patch_load_pops_up_in_the_same_tick() {
    let mut device = device();
    device.report(1);
    device.press_main();
    assert_eq!(device.popup_text(), None);
    let patch = split_system_patch_documents(&device.runner.config_payload())
        .unwrap()
        .patch;
    device
        .runtime
        .dispatch(
            RuntimeDispatchInput::HostMessage(HostMessage::RuntimeResult {
                result: RuntimeStoreResult::LoadDefaultResult {
                    payload: Some(patch),
                },
            }),
            &mut device.runner,
            &mut device.host,
        )
        .unwrap();
    device.runtime.update_native_presentation_metrics(
        RuntimePresentationMetrics {
            audio_misses: 2,
            ..Default::default()
        },
        Instant::now(),
    );
    device
        .runtime
        .advance_duration_with_output(
            Duration::from_millis(1),
            &mut device.runner,
            &mut device.host,
        )
        .unwrap();
    assert_eq!(device.popup_text().as_deref(), Some(AUDIO_OVERLOAD_TEXT));
}

#[test]
fn a_new_engine_counting_from_0_after_a_patch_load_pops_up_on_its_first_miss() {
    let mut device = device();
    device.report(5);
    device.press_main();
    let patch = split_system_patch_documents(&device.runner.config_payload())
        .unwrap()
        .patch;
    device
        .runtime
        .dispatch(
            RuntimeDispatchInput::HostMessage(HostMessage::RuntimeResult {
                result: RuntimeStoreResult::LoadDefaultResult {
                    payload: Some(patch),
                },
            }),
            &mut device.runner,
            &mut device.host,
        )
        .unwrap();
    let advance = |device: &mut Device| {
        device
            .runtime
            .advance_duration_with_output(
                Duration::from_millis(1),
                &mut device.runner,
                &mut device.host,
            )
            .unwrap();
    };
    advance(&mut device);
    assert_eq!(device.popup_text(), None, "the old engine's 5 are dropped");
    for audio_misses in [0, 1] {
        device.runtime.update_native_presentation_metrics(
            RuntimePresentationMetrics {
                audio_misses,
                ..Default::default()
            },
            Instant::now(),
        );
    }
    advance(&mut device);
    assert_eq!(device.popup_text().as_deref(), Some(AUDIO_OVERLOAD_TEXT));
}

/// The patch-load count the first full audio config in `messages` carries to the engine.
fn patch_load_in(messages: &[RunnerMessage]) -> Option<u64> {
    audio_configs(messages).find_map(|config| config["patchLoad"].as_u64())
}

fn queued_patch_load(device: &mut Device) -> Option<u64> {
    patch_load_in(&device.runner.messages_with_snapshot().unwrap())
}

/// A real edit through the menu that sends the engine a full audio config: a Mix route change.
fn edit_route(device: &mut Device) -> Option<u64> {
    let _ = device.runner.messages_with_snapshot().unwrap();
    let mut messages = device.pick("instruments.0.mixer.route", 1);
    messages.extend(device.runner.messages_with_snapshot().unwrap());
    patch_load_in(&messages)
}

#[test]
fn only_a_patch_load_that_changes_the_sound_tells_the_engine_to_forget_what_cpu_guard_learned() {
    let mut device = device();
    let before = edit_route(&mut device);
    assert!(before.is_some(), "the edit sends a full audio config");

    device.load_patch_with(|patch| {
        patch["runtimeConfig"]["instruments"][0]["synth"]["amp"]["gainPct"] = json!(71);
    });
    let loaded = queued_patch_load(&mut device);
    assert!(loaded.is_some(), "the load sends a full audio config");
    assert_ne!(loaded, before, "a load that changes the sound");
    assert_eq!(
        edit_route(&mut device),
        loaded,
        "an edit keeps what CPU Guard learned"
    );
    device.load_patch();
    assert_eq!(
        edit_route(&mut device),
        loaded,
        "reloading the same sound carries the same load"
    );
}
