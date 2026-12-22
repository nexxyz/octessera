//! A device for the Audio Overload tests: the runtime and the runner, with a stand-in for the
//! engine that takes the miss epoch of each full audio config it applies.
use super::super::super::tests::device_input;
use super::super::super::{split_system_patch_documents, NativeRunnerConfig};
use super::*;
use crate::tests::support::FakeHost;
use crate::{
    HostMessage, PlaybackRuntime, RunnerMessage, RuntimeAudioCommand, RuntimeConfig,
    RuntimeDispatchInput, RuntimeErrorCode, RuntimeErrorDomain, RuntimeErrorFacts,
    RuntimeOperation, RuntimePresentationMetrics, RuntimeStoreResult,
};
use std::time::{Duration, Instant};

pub(super) struct Device {
    pub(super) runtime: PlaybackRuntime,
    pub(super) runner: NativeRunner,
    pub(super) host: FakeHost,
    /// The full audio configs queued for the engine and not taken yet, and the miss epoch of the
    /// one it plays.
    queued: Vec<(u64, serde_json::Value)>,
    epoch: u64,
}

impl Device {
    pub(super) fn new(config: NativeRunnerConfig) -> Self {
        let mut runner = NativeRunner::new(config).unwrap();
        runner.display.oled_splash_until = Some(Instant::now() - Duration::from_millis(1));
        let mut device = Self {
            runtime: PlaybackRuntime::new(RuntimeConfig::default()),
            runner,
            host: FakeHost::default(),
            queued: Vec::new(),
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

    /// The engine takes every full audio config queued for it, in order; one from a new miss
    /// epoch counts its misses from 0.
    pub(super) fn engine_takes_queued_configs(&mut self) {
        self.queue_runner_configs();
        for (_, config) in std::mem::take(&mut self.queued) {
            self.engine_takes(&config);
        }
    }

    /// The prep worker merges the queued configs and the engine takes only the newest.
    pub(super) fn engine_takes_the_last_queued_config(&mut self) {
        self.queue_runner_configs();
        if let Some((_, config)) = std::mem::take(&mut self.queued).pop() {
            self.engine_takes(&config);
        }
    }

    /// The prep worker merges the queued configs and fails to prepare the newest: the engine
    /// keeps what it plays, and the failure reaches the runner by that config's revision.
    pub(super) fn prep_fails_the_queued_configs(&mut self) {
        self.queue_runner_configs();
        let (revision, _) = std::mem::take(&mut self.queued)
            .pop()
            .expect("a config to fail");
        let failure = RuntimeStoreResult::RuntimeFailure {
            error: RuntimeErrorFacts::new(
                RuntimeErrorDomain::Audio,
                RuntimeErrorCode::OperationFailed,
                RuntimeOperation::AudioCommand,
                Some("sample decode failed".into()),
            ),
        }
        .with_identity("audio-1".into(), Some(revision));
        self.runtime
            .dispatch(
                RuntimeDispatchInput::HostMessage(HostMessage::RuntimeResult { result: failure }),
                &mut self.runner,
                &mut self.host,
            )
            .unwrap();
    }

    /// The audio output reopens with a new engine, which counts from 0 in epoch 0 and has not
    /// taken a config yet; what was queued for the old one is gone.
    pub(super) fn engine_restarts(&mut self) {
        self.queue_runner_configs();
        self.queued.clear();
        self.epoch = 0;
    }

    fn queue_runner_configs(&mut self) {
        let messages = self.runner.messages_with_snapshot().unwrap();
        self.queue(&messages);
    }

    fn queue(&mut self, messages: &[RunnerMessage]) {
        self.queued.extend(
            audio_config_commands(messages).map(|(revision, config)| (revision, config.clone())),
        );
    }

    fn engine_takes(&mut self, config: &serde_json::Value) {
        self.epoch = config["missEpoch"]
            .as_u64()
            .expect("every audio config has its epoch");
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
        self.queue(&messages);
        messages
    }

    /// Picks a menu value with the encoder through the runtime, which hands the runner's audio
    /// commands to the host as a board does.
    pub(super) fn pick_through_the_runtime(&mut self, key: &str, delta: i32) {
        assert!(self.runner.menu.focus_item_key(key));
        for input in [
            json!({ "type": "encoder_press", "id": "main" }),
            json!({ "type": "encoder_turn", "delta": delta, "id": "main" }),
            json!({ "type": "encoder_press", "id": "main" }),
        ] {
            self.runtime
                .dispatch_host_message(
                    HostMessage::DeviceInput {
                        input,
                        request_snapshot: None,
                    },
                    &mut self.runner,
                    &mut self.host,
                )
                .unwrap();
        }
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
    audio_config_commands(messages).map(|(_, config)| config)
}

fn audio_config_commands(
    messages: &[RunnerMessage],
) -> impl Iterator<Item = (u64, &serde_json::Value)> {
    messages
        .iter()
        .filter_map(|message| match message {
            RunnerMessage::AudioCommands { commands } => Some(commands),
            _ => None,
        })
        .flatten()
        .filter_map(|command| match command {
            RuntimeAudioCommand::SetAudioConfig {
                revision, config, ..
            } => Some((*revision, config)),
            _ => None,
        })
}
