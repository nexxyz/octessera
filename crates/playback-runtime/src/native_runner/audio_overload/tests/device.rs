//! A device for the Audio Overload tests: the runtime and the runner, with a stand-in for the
//! engine that starts a new miss epoch when it takes a new patch load or CPU Guard mode.
use super::super::super::tests::device_input;
use super::super::super::{split_system_patch_documents, NativeRunnerConfig};
use super::*;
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
    /// The patch load and CPU Guard mode the engine plays, and the epoch it counts misses in.
    engine: Option<(serde_json::Value, serde_json::Value)>,
    epoch: u32,
}

impl Device {
    pub(super) fn new(config: NativeRunnerConfig) -> Self {
        let mut runner = NativeRunner::new(config).unwrap();
        runner.display.oled_splash_until = Some(Instant::now() - Duration::from_millis(1));
        let mut device = Self {
            runtime: PlaybackRuntime::new(RuntimeConfig::default()),
            runner,
            host: FakeHost::default(),
            engine: None,
            epoch: 0,
        };
        device.engine_takes_queued_configs();
        device
    }

    /// The runtime takes the runner's re-arm, as right after the dispatch that made it, and the
    /// engine then takes the configs the runner queued.
    pub(super) fn settle(&mut self) {
        self.runtime_takes_rearm();
        self.engine_takes_queued_configs();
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

    /// The engine takes the full audio configs the runner queued: a new patch load or CPU Guard
    /// mode starts a new epoch, counting its misses from 0.
    pub(super) fn engine_takes_queued_configs(&mut self) {
        let messages = self.runner.messages_with_snapshot().unwrap();
        self.engine_takes(&messages);
    }

    pub(super) fn engine_takes(&mut self, messages: &[RunnerMessage]) {
        for config in audio_configs(messages) {
            let taken = (
                config["patchLoad"].clone(),
                config["voiceStealingMode"].clone(),
            );
            if self
                .engine
                .replace(taken.clone())
                .is_some_and(|before| before != taken)
            {
                self.epoch += 1;
            }
        }
    }

    /// The engine's audio status arrives with this many misses in its current epoch; returns
    /// how many messages it sent the runner.
    pub(super) fn report(&mut self, audio_misses: u32) -> usize {
        let output = self.runtime.update_presentation_metrics(
            RuntimePresentationMetrics {
                audio_misses,
                audio_miss_epoch: self.epoch,
                ..Default::default()
            },
            Instant::now(),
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
        self.engine_takes(&messages);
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
