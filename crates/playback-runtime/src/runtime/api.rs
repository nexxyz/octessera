use super::{
    CoreRunner, HostAdapter, PlaybackRuntime, RuntimeConfig, RuntimeDispatchInput, RuntimeIngest,
};
use crate::protocol::{
    HostMessage, RunnerMessage, RuntimeAdapterError, RuntimeErrorDomain, RuntimeErrorMetadata,
    RuntimeOperation, RuntimeRecovery, RuntimeStatus, RuntimeStoreResult, RuntimeTransportState,
    SyncSource,
};
use serde_json::Value;
use std::time::Duration;

impl PlaybackRuntime {
    pub fn new(config: RuntimeConfig) -> Self {
        Self {
            config,
            pulse_phase: super::pulse_phase::PulsePhase::default(),
            idle_next_clock: None,
            last_clock_at: None,
            now: Duration::ZERO,
            clock_anchor: None,
            sequenced_at: None,
            ingest_stamp: None,
            sequenced_delay: super::sequenced_time::DEFAULT_SEQUENCED_OUTPUT_DELAY,
            last_good_status: None,
            presented_status: None,
            last_good_snapshot: None,
            presented_snapshot: None,
            latched_errors: Vec::new(),
            shown_save_failures: Vec::new(),
            processed_result_keys: Vec::new(),
            last_snapshot_revision: 0,
            scheduled_note_offs: std::collections::VecDeque::new(),
            scheduled_note_offs_dirty: false,
            sounding_notes: Default::default(),
            mirrored_held_notes: Default::default(),
            sent_midi_notes: Default::default(),
            bend_msb: [64; 16],
            held_bends: [None; 16],
            poly_key: [0; 16],
            internal_bend_msb: [64; 16],
            internal_bend: [8192; 16],
            mirrored_bend: [8192; 16],
            active_sensing_at: None,
            relaying_note: None,
            relaying_control: None,
            request_next_snapshot: false,
            audio_misses: 0,
            audio_miss_epoch: 0,
            audio_miss_watch: super::oled::AudioMissWatch::Above(0),
            audio_miss_unshown: false,
            audio_config_refused: false,
            next_request_id: 0,
            oled: super::oled::RuntimeOled::default(),
            dispatch_profile: super::dispatch_profile::RuntimeDispatchProfile::from_environment(),
        }
    }

    pub fn config(&self) -> &RuntimeConfig {
        &self.config
    }

    pub fn set_config(&mut self, config: RuntimeConfig) {
        self.config = config;
    }

    pub(super) fn adapter_error_metadata(
        &self,
        error: RuntimeAdapterError,
        domain: RuntimeErrorDomain,
        operation: RuntimeOperation,
        recovery: RuntimeRecovery,
        request_id: Option<String>,
        revision: Option<u64>,
    ) -> RuntimeErrorMetadata {
        error.into_metadata(domain, operation, recovery, request_id, revision)
    }

    pub fn request_next_snapshot(&mut self) {
        self.request_next_snapshot = true;
    }

    pub fn dispatch_runtime_tick<R: CoreRunner, H: HostAdapter>(
        &mut self,
        runner: &mut R,
        host: &mut H,
    ) -> Result<RuntimeIngest, String> {
        let status_before_tick = self.last_status().cloned();
        let mut output = self.dispatch(
            RuntimeDispatchInput::HostMessage(HostMessage::TransportPulseStep {
                pulses: 0,
                source: self.config.sync_source.clone(),
                at_ppqn_pulse: self.last_status().map(|status| status.current_ppqn_pulse),
                request_snapshot: Some(false),
            }),
            runner,
            host,
        )?;
        if let Some(status_before_tick) = status_before_tick {
            if let Some(index) = output.messages.iter().position(|message| {
                matches!(
                    message,
                    RunnerMessage::RuntimeStatus { status }
                        if status == &status_before_tick
                )
            }) {
                output.messages.remove(index);
            }
        }
        Ok(output)
    }

    pub fn has_scheduled_midi(&self) -> bool {
        !self.scheduled_note_offs.is_empty()
    }

    /// Time from the last advance until the earliest scheduled note-off is due.
    pub fn time_until_next_scheduled_midi(&self) -> Option<Duration> {
        self.scheduled_note_offs
            .iter()
            .map(|message| message.due_at.saturating_sub(self.now))
            .min()
    }

    pub fn last_snapshot(&self) -> Option<&Value> {
        self.presented_snapshot.as_ref()
    }

    pub fn last_good_snapshot(&self) -> Option<&Value> {
        self.last_good_snapshot.as_ref()
    }

    pub fn last_snapshot_revision(&self) -> u64 {
        self.last_snapshot_revision
    }

    pub fn last_status(&self) -> Option<&RuntimeStatus> {
        self.presented_status.as_ref()
    }

    pub fn last_good_status(&self) -> Option<&RuntimeStatus> {
        self.last_good_status.as_ref()
    }

    pub fn latched_errors(&self) -> &[RuntimeErrorMetadata] {
        &self.latched_errors
    }

    /// Whether the top latched error is drawn over the whole screen, as every one is except the
    /// concise MIDI input-list failure, which keeps the menu frame.
    pub fn shows_full_screen_error(&self) -> bool {
        self.latched_errors.last().is_some_and(|error| {
            !crate::protocol::is_midi_input_list_failure(
                &error.domain,
                &error.code,
                &error.operation,
            )
        })
    }

    /// A save run by hand latches its own failure again even after a retried one was shown.
    pub fn forget_shown_save_failure(&mut self, operation: &RuntimeOperation) {
        self.shown_save_failures.retain(|shown| shown != operation);
    }

    pub fn latch_error(&mut self, error: RuntimeErrorMetadata) {
        eprintln!("{}", error.log_line());
        self.latched_errors
            .retain(|current| !same_error_identity(current, &error));
        self.latched_errors.push(error);
        self.refresh_presentations();
    }

    pub fn clear_error(&mut self, operation: RuntimeOperation) {
        self.clear_error_with_identity(operation, None, None);
    }

    pub fn clear_error_with_identity(
        &mut self,
        operation: RuntimeOperation,
        request_id: Option<&str>,
        revision: Option<u64>,
    ) {
        let previous_len = self.latched_errors.len();
        self.latched_errors.retain(|error| {
            error.operation != operation
                || error.request_id.as_deref() != request_id
                || error.revision != revision
        });
        if self.latched_errors.len() != previous_len {
            self.refresh_presentations();
        }
    }

    pub fn ingest_runtime_result(&mut self, result: &RuntimeStoreResult) {
        self.apply_runtime_result(result, None);
    }

    pub fn advance<R: CoreRunner, H: HostAdapter>(
        &mut self,
        elapsed_ms: u64,
        runner: &mut R,
        host: &mut H,
    ) -> Result<(), String> {
        self.advance_duration(Duration::from_millis(elapsed_ms), runner, host)
    }

    pub fn advance_duration<R: CoreRunner, H: HostAdapter>(
        &mut self,
        elapsed: Duration,
        runner: &mut R,
        host: &mut H,
    ) -> Result<(), String> {
        let output = self.advance_duration_with_output(elapsed, runner, host)?;
        self.requeue_discarded_output(&output);
        Ok(())
    }

    pub fn advance_duration_with_output<R: CoreRunner, H: HostAdapter>(
        &mut self,
        elapsed: Duration,
        runner: &mut R,
        host: &mut H,
    ) -> Result<RuntimeIngest, String> {
        self.now = self.now.saturating_add(elapsed);
        let mut output = RuntimeIngest::default();
        let sent = self
            .flush_scheduled_midi(host)
            .and_then(|()| self.send_idle_clocks(host));
        if let Err(error) = sent {
            let metadata = self.adapter_error_metadata(
                error,
                RuntimeErrorDomain::Midi,
                RuntimeOperation::MidiMessage,
                RuntimeRecovery::StopAndSilence,
                None,
                None,
            );
            self.latch_error(metadata);
            output.merge(self.best_effort_stop_and_silence(runner, host));
            self.append_presentations(&mut output);
            return Ok(output);
        }
        output.merge(self.release_keys_when_active_sensing_stops(runner, host)?);
        self.follow_audio_overload_rearm(runner);
        if std::mem::take(&mut self.audio_miss_unshown) {
            output.merge(self.dispatch(
                RuntimeDispatchInput::HostMessage(super::oled::audio_overload_message()),
                runner,
                host,
            )?);
        }
        if self.config.sync_source == SyncSource::External {
            return Ok(output);
        }
        if self
            .last_good_status
            .as_ref()
            .is_none_or(|status| status.transport != RuntimeTransportState::Playing)
        {
            return Ok(output);
        }

        let pulses = self.pulse_phase.advance(elapsed, self.config.bpm);
        if pulses == 0 {
            if self.request_next_snapshot || runner.lfo_sub_pulse_due() {
                let request_snapshot = std::mem::take(&mut self.request_next_snapshot);
                output.merge(
                    self.dispatch(
                        RuntimeDispatchInput::HostMessage(HostMessage::TransportPulseStep {
                            pulses: 0,
                            source: SyncSource::Internal,
                            at_ppqn_pulse: self
                                .last_good_status
                                .as_ref()
                                .map(|status| status.current_ppqn_pulse),
                            request_snapshot: Some(request_snapshot),
                        }),
                        runner,
                        host,
                    )?,
                );
            }
            return Ok(output);
        }

        let request_snapshot = if self.request_next_snapshot {
            self.request_next_snapshot = false;
            Some(true)
        } else {
            None
        };
        let step_pulses = super::sequenced_time::pulses_per_step(pulses);
        for step in 0..pulses / step_pulses {
            let last_index = (step + 1) * step_pulses - 1;
            self.sequenced_at = self.pulse_stamp(step * step_pulses, pulses);
            let step = self.dispatch(
                RuntimeDispatchInput::HostMessage(HostMessage::TransportPulseStep {
                    pulses: step_pulses,
                    source: SyncSource::Internal,
                    at_ppqn_pulse: self
                        .last_good_status
                        .as_ref()
                        .map(|status| status.current_ppqn_pulse),
                    request_snapshot: request_snapshot.filter(|_| last_index + 1 == pulses),
                }),
                runner,
                host,
            );
            self.sequenced_at = None;
            let step = step?;
            if step.messages.iter().any(is_status) {
                output.messages.retain(|message| !is_status(message));
            }
            output.merge(step);
        }
        Ok(output)
    }

    pub fn panic<H: HostAdapter>(&mut self, host: &mut H) -> Result<(), String> {
        self.scheduled_note_offs.clear();
        self.scheduled_note_offs_dirty = false;
        let sent_at = host.now();
        for bytes in crate::timed_midi_sender::midi_panic_messages() {
            self.sent_midi_notes.remember(&bytes, sent_at, false);
        }
        host.panic_external_midi()
            .map_err(|error| error.to_string())
    }

    pub fn ingest_runner_messages<H: HostAdapter>(
        &mut self,
        messages: Vec<RunnerMessage>,
        host: &mut H,
    ) -> Result<Vec<HostMessage>, String> {
        let output = self.ingest_runner_messages_with_output(messages, host)?;
        self.requeue_discarded_output(&output);
        Ok(output.follow_ups)
    }

    pub fn ingest_runner_messages_with_output<H: HostAdapter>(
        &mut self,
        messages: Vec<RunnerMessage>,
        host: &mut H,
    ) -> Result<RuntimeIngest, String> {
        let mut output = self.ingest_core_messages_without_runner(messages, host)?;
        if let Err(error) = self.flush_scheduled_midi(host) {
            let metadata = self.adapter_error_metadata(
                error,
                RuntimeErrorDomain::Midi,
                RuntimeOperation::MidiMessage,
                RuntimeRecovery::StopAndSilence,
                None,
                None,
            );
            self.latch_error(metadata);
            self.best_effort_host_silence(host, &mut output);
            output.follow_ups.push(HostMessage::TransportStop);
            self.append_presentations(&mut output);
        }
        Ok(output)
    }

    pub(super) fn requeue_discarded_output(&mut self, output: &RuntimeIngest) {
        self.oled.requeue_if_current_frame_was_published(output);
    }
}

fn is_status(message: &RunnerMessage) -> bool {
    matches!(message, RunnerMessage::RuntimeStatus { .. })
}

fn same_error_identity(left: &RuntimeErrorMetadata, right: &RuntimeErrorMetadata) -> bool {
    left.operation == right.operation
        && left.request_id == right.request_id
        && left.revision == right.revision
}
