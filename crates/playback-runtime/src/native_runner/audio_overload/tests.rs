use super::super::tests::device_input;
use super::super::{split_system_patch_documents, NativeRunnerConfig};
use super::*;
use crate::tests::support::FakeHost;
use crate::{
    PlaybackRuntime, RunnerMessage, RuntimeAudioCommand, RuntimeConfig, RuntimeDispatchInput,
    RuntimePresentationMetrics, RuntimeStoreResult,
};
use serde_json::json;
use std::time::{Duration, Instant};

struct Device {
    runtime: PlaybackRuntime,
    runner: NativeRunner,
    host: FakeHost,
}

impl Device {
    fn new(config: NativeRunnerConfig) -> Self {
        let mut runner = NativeRunner::new(config).unwrap();
        runner.display.oled_splash_until = Some(Instant::now() - Duration::from_millis(1));
        runner.messages_with_snapshot().unwrap();
        Self {
            runtime: PlaybackRuntime::new(RuntimeConfig::default()),
            runner,
            host: FakeHost::default(),
        }
    }

    /// The engine's audio status arrives with this many Auto miss cuts since it started.
    fn report(&mut self, audio_misses: u32) {
        let output = self.runtime.update_presentation_metrics(
            RuntimePresentationMetrics {
                audio_misses,
                ..Default::default()
            },
            Instant::now(),
        );
        for follow_up in output.follow_ups {
            self.runtime
                .dispatch(
                    RuntimeDispatchInput::HostMessage(follow_up),
                    &mut self.runner,
                    &mut self.host,
                )
                .unwrap();
        }
    }

    fn popup_text(&self) -> Option<String> {
        self.runner
            .display
            .help_popup
            .as_ref()
            .filter(|popup| popup.title == AUDIO_OVERLOAD_TITLE)
            .map(|popup| popup.lines.join(" "))
    }

    fn press_main(&mut self) {
        device_input(
            &mut self.runner,
            json!({ "type": "encoder_press", "id": "main" }),
        );
    }

    fn turn_main(&mut self, delta: i32) {
        device_input(
            &mut self.runner,
            json!({ "type": "encoder_turn", "delta": delta, "id": "main" }),
        );
    }

    fn pick(&mut self, key: &str, delta: i32) {
        assert!(self.runner.menu.focus_item_key(key));
        self.press_main();
        self.turn_main(delta);
        self.press_main();
    }

    fn load_patch(&mut self) {
        self.load_patch_with(|_| {});
    }

    fn load_patch_with(&mut self, edit: impl FnOnce(&mut serde_json::Value)) {
        let mut patch = split_system_patch_documents(&self.runner.config_payload())
            .unwrap()
            .patch;
        edit(&mut patch);
        self.runner
            .apply_store_result(RuntimeStoreResult::LoadDefaultResult {
                payload: Some(patch),
            })
            .unwrap();
    }
}

fn device() -> Device {
    Device::new(NativeRunnerConfig::default())
}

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
    device.report(2);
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
    device.report(3);
    assert_eq!(device.popup_text().as_deref(), Some(AUDIO_OVERLOAD_TEXT));
}

#[test]
fn a_new_engine_counting_from_zero_pops_up_only_once_it_cuts() {
    let mut device = device();
    device.report(5);
    device.press_main();
    device.load_patch();

    device.report(0);
    assert_eq!(device.popup_text(), None, "a restart to 0 is no cut");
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

/// The patch-load count the next full audio config carries to the engine.
fn queued_patch_load(device: &mut Device) -> Option<u64> {
    device
        .runner
        .messages_with_snapshot()
        .unwrap()
        .iter()
        .filter_map(|message| match message {
            RunnerMessage::AudioCommands { commands } => Some(commands),
            _ => None,
        })
        .flatten()
        .find_map(|command| match command {
            RuntimeAudioCommand::SetAudioConfig { config, .. } => config["patchLoad"].as_u64(),
            _ => None,
        })
}

#[test]
fn only_a_patch_load_that_changes_the_sound_tells_the_engine_to_forget_what_cpu_guard_learned() {
    let mut device = device();
    device.runner.commit_full_configuration_runtime_plan();
    assert_eq!(queued_patch_load(&mut device), Some(0));

    device.load_patch_with(|patch| {
        patch["runtimeConfig"]["instruments"][0]["synth"]["amp"]["gainPct"] = json!(71);
    });
    assert_eq!(queued_patch_load(&mut device), Some(1));
    device.runner.commit_full_configuration_runtime_plan();
    assert_eq!(
        queued_patch_load(&mut device),
        Some(1),
        "an edit keeps what CPU Guard learned"
    );
    device.load_patch();
    device.runner.commit_full_configuration_runtime_plan();
    assert_eq!(
        queued_patch_load(&mut device),
        Some(1),
        "reloading the same sound carries the same load"
    );
}
