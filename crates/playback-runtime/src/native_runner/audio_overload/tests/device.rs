//! A device for the Audio Overload tests: the runtime and the runner, with a clock for the audio
//! statuses the engine sends.
use super::super::super::tests::device_input;
use super::super::super::{split_system_patch_documents, NativeRunnerConfig};
use super::*;
use crate::runtime::AUDIO_OVERLOAD_QUIET_PERIOD;
use crate::tests::support::FakeHost;
use crate::{
    PlaybackRuntime, RunnerMessage, RuntimeAudioCommand, RuntimeConfig, RuntimeDispatchInput,
    RuntimePresentationMetrics, RuntimeStoreResult,
};
use std::time::{Duration, Instant};

pub(super) struct Device {
    pub(super) runtime: PlaybackRuntime,
    pub(super) runner: NativeRunner,
    pub(super) host: FakeHost,
    /// When the next audio status arrives, and the miss count the last one carried.
    now: Instant,
    misses: u32,
}

impl Device {
    pub(super) fn new(config: NativeRunnerConfig) -> Self {
        let mut runner = NativeRunner::new(config).unwrap();
        runner.display.oled_splash_until =
            Some(runner.display.transients.now() - Duration::from_millis(1));
        Self {
            runtime: PlaybackRuntime::new(RuntimeConfig::default()),
            runner,
            host: FakeHost::default(),
            now: Instant::now(),
            misses: 0,
        }
    }

    /// The runtime takes the runner's re-arm, and the quiet period it starts passes with no new
    /// miss.
    pub(super) fn settle(&mut self) {
        self.runtime_takes_rearm();
        self.report(self.misses);
        self.wait(AUDIO_OVERLOAD_QUIET_PERIOD);
    }

    pub(super) fn runtime_takes_rearm(&mut self) {
        self.runtime
            .advance_duration_with_output(
                Duration::from_millis(1),
                &mut self.runner,
                &mut self.host,
            )
            .unwrap();
    }

    pub(super) fn wait(&mut self, duration: Duration) {
        self.now += duration;
    }

    /// The engine's audio status arrives with this many misses; returns how many messages it
    /// sent the runner.
    pub(super) fn report(&mut self, audio_misses: u32) -> usize {
        self.misses = audio_misses;
        let output = self.runtime.update_presentation_metrics(
            RuntimePresentationMetrics {
                audio_misses,
                ..Default::default()
            },
            self.now,
        );
        let sent = output.follow_ups.len();
        for follow_up in output.follow_ups {
            self.runtime
                .dispatch(
                    RuntimeDispatchInput::HostMessage(follow_up),
                    &mut self.runner,
                    &mut self.host,
                )
                .unwrap();
        }
        sent
    }

    pub(super) fn popup_text(&self) -> Option<String> {
        self.runner
            .display
            .help_popup
            .as_ref()
            .filter(|popup| popup.title == AUDIO_OVERLOAD_TITLE)
            .map(|popup| popup.lines.join(" "))
    }

    pub(super) fn press_main(&mut self) -> Vec<RunnerMessage> {
        device_input(
            &mut self.runner,
            json!({ "type": "encoder_press", "id": "main" }),
        )
    }

    pub(super) fn turn_main(&mut self, delta: i32) -> Vec<RunnerMessage> {
        device_input(
            &mut self.runner,
            json!({ "type": "encoder_turn", "delta": delta, "id": "main" }),
        )
    }

    pub(super) fn pick(&mut self, key: &str, delta: i32) -> Vec<RunnerMessage> {
        assert!(self.runner.menu.focus_item_key(key));
        let mut messages = self.press_main();
        messages.extend(self.turn_main(delta));
        messages.extend(self.press_main());
        messages
    }

    pub(super) fn load_patch(&mut self) {
        self.load_patch_with(|_| {});
    }

    pub(super) fn load_patch_with(&mut self, edit: impl FnOnce(&mut serde_json::Value)) {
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

pub(super) fn device() -> Device {
    Device::new(NativeRunnerConfig::default())
}

/// The full audio configs `messages` carry to the engine.
pub(super) fn audio_configs(
    messages: &[RunnerMessage],
) -> impl Iterator<Item = &serde_json::Value> {
    messages
        .iter()
        .filter_map(|message| match message {
            RunnerMessage::AudioCommands { commands } => Some(commands),
            _ => None,
        })
        .flatten()
        .filter_map(|command| match command {
            RuntimeAudioCommand::SetAudioConfig { config, .. } => Some(config),
            _ => None,
        })
}
