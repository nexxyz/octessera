use super::dispatch_profile::Stage;
use super::midi_echo::MidiInput;
use super::{CoreRunner, HostAdapter, PlaybackRuntime, RuntimeDispatchInput, RuntimeIngest};
use crate::protocol::{
    HostMessage, RunnerMessage, RuntimeErrorDomain, RuntimeErrorMetadata, RuntimeOperation,
    RuntimeRecovery,
};

impl PlaybackRuntime {
    pub fn dispatch<R: CoreRunner, H: HostAdapter>(
        &mut self,
        input: RuntimeDispatchInput,
        runner: &mut R,
        host: &mut H,
    ) -> Result<RuntimeIngest, String> {
        if let Some(profile) = self.dispatch_profile.as_mut() {
            profile.active = false;
            if let RuntimeDispatchInput::HostMessage(HostMessage::TransportPulseStep {
                pulses,
                source,
                request_snapshot,
                ..
            }) = &input
            {
                if *source == crate::protocol::SyncSource::Internal
                    && (*pulses > 0 || *request_snapshot == Some(true))
                    && self.last_good_status.as_ref().is_some_and(|status| {
                        status.transport == crate::RuntimeTransportState::Playing
                    })
                {
                    profile.begin(*pulses, *request_snapshot == Some(true));
                }
            }
        }
        if let RuntimeDispatchInput::HostMessage(message) = &input {
            let from_midi_in = matches!(
                message,
                HostMessage::MidiNote { .. } | HostMessage::MidiControlChange { .. }
            );
            if from_midi_in && self.active_sensing_at.is_some() {
                self.active_sensing_at = Some(host.now());
            }
            if self.is_midi_in_echo(message, host.now()) {
                return Ok(RuntimeIngest::default());
            }
        }
        let dispatch_started = self
            .dispatch_profile
            .as_ref()
            .and_then(|profile| profile.start());
        let result = self.dispatch_inner(input, runner, host);
        self.follow_audio_overload_rearm(runner);
        if let Some(profile) = self.dispatch_profile.as_mut() {
            profile.finish(dispatch_started);
        }
        result
    }

    /// A note-on or CC from MIDI In that is what Octessera itself just sent, coming back.
    fn is_midi_in_echo(&mut self, message: &HostMessage, now: std::time::Instant) -> bool {
        if !self.config.midi_echo_guard {
            return false;
        }
        match *message {
            HostMessage::MidiNote {
                channel,
                note,
                velocity,
            } => self.sent_midi_notes.take_echo(
                super::MidiNote {
                    channel,
                    note,
                    velocity,
                },
                now,
            ),
            HostMessage::MidiControlChange {
                channel,
                controller,
                value,
                detail,
            } => self.sent_midi_notes.take_cc_echo(
                &super::MidiControlChange {
                    channel,
                    controller,
                    value,
                    detail,
                },
                now,
            ),
            _ => false,
        }
    }

    pub(super) fn dispatch_inner<R: CoreRunner, H: HostAdapter>(
        &mut self,
        input: RuntimeDispatchInput,
        runner: &mut R,
        host: &mut H,
    ) -> Result<RuntimeIngest, String> {
        let mut output = RuntimeIngest::default();
        let previous_snapshot_revision = self.last_snapshot_revision;
        let mut queue = match input {
            RuntimeDispatchInput::HostMessage(message) => {
                std::collections::VecDeque::from([message])
            }
            RuntimeDispatchInput::RunnerMessages(messages) => {
                let ingest = self.ingest_core_messages(messages, runner, host)?;
                output.messages.extend(ingest.messages);
                std::collections::VecDeque::from(ingest.follow_ups)
            }
        };
        while let Some(next) = queue.pop_front() {
            let midi_input = MidiInput::of(&next);
            let gated_error = match &next {
                HostMessage::DeviceInput { input, .. } => self
                    .latched_errors
                    .last()
                    .cloned()
                    .map(|error| (input.clone(), error)),
                _ => None,
            };
            let next = match gated_error.as_ref() {
                Some((input, _)) => HostMessage::PresentedRuntimeErrorInput {
                    input: input.clone(),
                },
                None => next,
            };
            let drained = runner.drain_before_config_load(&next);
            if !drained.is_empty() {
                let ingest = self.ingest_core_messages(drained, runner, host)?;
                output.messages.extend(ingest.messages);
                queue.extend(ingest.follow_ups);
            }
            let store_result_handoff = is_store_result_handoff(&next);
            if !store_result_handoff {
                self.observe_host_message(&next, None);
            }
            let mut acknowledge_restored_state = false;
            let send_started = self
                .dispatch_profile
                .as_ref()
                .and_then(|profile| profile.start_send(&next));
            let responses = if store_result_handoff {
                runner.send_store_result_handoff(next).map(
                    |(responses, accepted, rehydration_accepted)| {
                        if let Some(accepted) = accepted.as_ref() {
                            self.apply_runtime_result(accepted, None);
                        }
                        acknowledge_restored_state = rehydration_accepted;
                        responses
                    },
                )
            } else {
                runner.send(next)
            };
            if let Some(profile) = self.dispatch_profile.as_mut() {
                profile.record_send(send_started);
            }
            let responses = match responses {
                Ok(responses) => responses,
                Err(message) => {
                    let error = RuntimeErrorMetadata::operation_failed(
                        RuntimeErrorDomain::Runtime,
                        RuntimeOperation::RuntimeDispatch,
                        RuntimeRecovery::StopAndSilence,
                        message.clone(),
                    );
                    self.latch_error(error);
                    output.merge(self.best_effort_stop_and_silence(runner, host));
                    break;
                }
            };
            if acknowledge_restored_state {
                host.acknowledge_restored_state()?;
            }
            let responses = if let Some((_, captured_error)) = gated_error {
                let dismissed = responses.iter().any(|message| {
                    matches!(message, RunnerMessage::PresentedRuntimeErrorDismissed)
                });
                let mut responses = responses;
                responses.retain(|message| {
                    !matches!(message, RunnerMessage::PresentedRuntimeErrorDismissed)
                });
                if dismissed
                    && self
                        .latched_errors
                        .last()
                        .is_some_and(|error| error == &captured_error)
                {
                    self.latched_errors.pop();
                    self.refresh_presentations();
                }
                responses
            } else {
                responses
            };
            let ingest_started = self
                .dispatch_profile
                .as_ref()
                .and_then(|profile| profile.start());
            self.midi_input = midi_input;
            let ingest = self.ingest_core_messages(responses, runner, host);
            self.midi_input = None;
            let ingest = ingest?;
            if let Some(profile) = self.dispatch_profile.as_mut() {
                profile.record(Stage::Ingest, ingest_started);
            }
            output.messages.extend(ingest.messages);
            queue.extend(ingest.follow_ups);
        }
        if let Err(error) = self.flush_scheduled_midi(host) {
            let metadata = error.into_metadata(
                RuntimeErrorDomain::Midi,
                RuntimeOperation::MidiMessage,
                RuntimeRecovery::StopAndSilence,
                None,
                None,
            );
            self.latch_error(metadata);
            output.merge(self.best_effort_stop_and_silence(runner, host));
        }
        if self.last_snapshot_revision != previous_snapshot_revision
            && !output
                .messages
                .iter()
                .any(|message| matches!(message, RunnerMessage::Snapshot { .. }))
        {
            self.append_presentations(&mut output);
        } else {
            self.append_status(&mut output);
        }
        Ok(output)
    }

    pub fn dispatch_host_message<R: CoreRunner, H: HostAdapter>(
        &mut self,
        message: HostMessage,
        runner: &mut R,
        host: &mut H,
    ) -> Result<RuntimeIngest, String> {
        self.dispatch(RuntimeDispatchInput::HostMessage(message), runner, host)
    }

    pub fn dispatch_runner_messages<R: CoreRunner, H: HostAdapter>(
        &mut self,
        messages: Vec<RunnerMessage>,
        runner: &mut R,
        host: &mut H,
    ) -> Result<RuntimeIngest, String> {
        self.dispatch(RuntimeDispatchInput::RunnerMessages(messages), runner, host)
    }
}

fn is_store_result_handoff(message: &HostMessage) -> bool {
    matches!(message, HostMessage::RuntimeResult { result }
        if matches!(result.operation(),
            RuntimeOperation::StoreLoadSystem
                | RuntimeOperation::StoreSaveSystem
                | RuntimeOperation::StoreLoadDefault))
}
