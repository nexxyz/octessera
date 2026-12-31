//! The runner's messages handed on to the host in order, each at the step it was sequenced for,
//! and the snapshot, audio and MIDI failures they report latched and recovered from.

use super::{CoreRunner, HostAdapter, PlaybackRuntime, RuntimeIngest};
use crate::protocol::{
    RunnerMessage, RuntimeAdapterError, RuntimeAudioCommand, RuntimeErrorDomain, RuntimeOperation,
    RuntimeRecovery,
};
use std::time::Duration;

impl PlaybackRuntime {
    pub(super) fn ingest_core_messages<R: CoreRunner, H: HostAdapter>(
        &mut self,
        messages: Vec<RunnerMessage>,
        runner: &mut R,
        host: &mut H,
    ) -> Result<RuntimeIngest, String> {
        self.ingest_core_messages_with_runner(messages, Some(runner), host)
    }

    pub(super) fn ingest_core_messages_without_runner<H: HostAdapter>(
        &mut self,
        messages: Vec<RunnerMessage>,
        host: &mut H,
    ) -> Result<RuntimeIngest, String> {
        self.ingest_core_messages_with_runner(messages, None, host)
    }

    pub(super) fn ingest_core_messages_with_runner<H: HostAdapter>(
        &mut self,
        messages: Vec<RunnerMessage>,
        runner: Option<&mut dyn CoreRunner>,
        host: &mut H,
    ) -> Result<RuntimeIngest, String> {
        let Some(start_stamp) = self.transport_start_stamp(&messages, host) else {
            return self.ingest_message_list(messages, runner, host);
        };
        let previous = self.sequenced_at.replace(start_stamp);
        let result = self.ingest_message_list(messages, runner, host);
        self.sequenced_at = previous;
        result
    }

    fn ingest_message_list<H: HostAdapter>(
        &mut self,
        messages: Vec<RunnerMessage>,
        mut runner: Option<&mut dyn CoreRunner>,
        host: &mut H,
    ) -> Result<RuntimeIngest, String> {
        self.profile_ingest_messages(&messages);
        let mut output = RuntimeIngest::default();
        let previous_snapshot_revision = self.last_snapshot_revision;
        let mut received_snapshot = false;
        let step_stamp = self.sequenced_at;
        let outer_stamp = std::mem::replace(&mut self.ingest_stamp, step_stamp);
        for message in messages {
            match message {
                RunnerMessage::SequencedOffset { nanos } => {
                    self.sequenced_at =
                        step_stamp.and_then(|at| at.checked_add(Duration::from_nanos(nanos)));
                }
                RunnerMessage::Snapshot { snapshot, oled } => {
                    if snapshot.is_object() {
                        if oled.is_some() {
                            self.oled.input = oled;
                        }
                        self.last_good_snapshot = Some(snapshot);
                        self.refresh_presented_snapshot();
                        received_snapshot = true;
                    } else {
                        let error = Self::snapshot_failure();
                        self.latch_error(error.clone());
                        self.apply_recovery(error.recovery, &mut runner, host, &mut output);
                        self.append_presentations(&mut output);
                    }
                }
                RunnerMessage::OledFrame { .. } => {}
                RunnerMessage::PresentedRuntimeErrorDismissed => {}
                RunnerMessage::SilenceInternalAudio => {
                    if let Err(error) = host.silence_internal_audio() {
                        self.latch_adapter_failure(
                            error,
                            RuntimeErrorDomain::Audio,
                            RuntimeOperation::TransportStop,
                            None,
                            None,
                        );
                        self.append_presentations(&mut output);
                    }
                }
                RunnerMessage::SendWaitingMidiNoteOffs => {
                    self.send_waiting_midi_note_offs(host);
                }
                RunnerMessage::PlatformEffects { effects } => {
                    for effect in effects {
                        self.forward_platform_effect(effect, &mut runner, host, &mut output);
                    }
                }
                RunnerMessage::MusicalEvents { events } => {
                    let sent = self.schedule_musical_events(events, host);
                    self.latch_musical_failure(sent, &mut output);
                }
                RunnerMessage::MidiEvents { events } => {
                    if let Err(error) = self.schedule_midi_events(events, host) {
                        self.latch_adapter_failure(
                            error,
                            RuntimeErrorDomain::Midi,
                            RuntimeOperation::MidiEvent,
                            None,
                            None,
                        );
                        self.append_presentations(&mut output);
                    }
                }
                RunnerMessage::AudioCommands { commands } => {
                    for command in commands {
                        let command = self.identify_audio_command(command);
                        match host.handle_audio_command(&command) {
                            Ok(()) => {
                                if !matches!(&command, RuntimeAudioCommand::SetAudioConfig { .. }) {
                                    self.clear_error(RuntimeOperation::AudioCommand);
                                }
                            }
                            Err(error) => {
                                let (request_id, revision) = match &command {
                                    RuntimeAudioCommand::SetAudioConfig {
                                        request_id,
                                        revision,
                                        ..
                                    } => (request_id.clone(), Some(*revision)),
                                    _ => (None, None),
                                };
                                self.latch_adapter_failure(
                                    error,
                                    RuntimeErrorDomain::Audio,
                                    RuntimeOperation::AudioCommand,
                                    request_id,
                                    revision,
                                );
                                self.append_presentations(&mut output);
                            }
                        }
                    }
                }
                RunnerMessage::PadEvents { events } => {
                    for event in events {
                        let sent = self.play_pad_event(&event, host);
                        self.latch_musical_failure(sent, &mut output);
                    }
                }
                RunnerMessage::TempoAnchor { anchor } => {
                    let sent = host.handle_tempo_anchor(&anchor, self.sequenced_at);
                    self.latch_musical_failure(sent, &mut output);
                }
                RunnerMessage::RuntimeStatus { status } => {
                    if let Err(error) = self.apply_runtime_status(status, host) {
                        self.latch_adapter_failure(
                            error,
                            RuntimeErrorDomain::Midi,
                            RuntimeOperation::MidiMessage,
                            None,
                            None,
                        );
                    }
                }
                RunnerMessage::RuntimeConfigChanged { config } => {
                    let mirror_error = self
                        .end_mirrored_held_notes(&config, host)
                        .and_then(|()| self.resync_mirrored_bends(&config, host))
                        .and_then(|()| self.send_held_bends(&config, host))
                        .err();
                    let disable_error =
                        if self.config().midi_out_enabled && !config.midi_out_enabled {
                            mirror_error
                                .or_else(|| self.flush_scheduled_midi_now(host).err())
                                .or(host.flush_external_midi().err())
                        } else {
                            mirror_error
                        };
                    if disable_error.is_some() {
                        self.clear_scheduled_midi();
                    }
                    self.set_config(config);
                    if let Some(error) = disable_error {
                        self.latch_adapter_failure(
                            error,
                            RuntimeErrorDomain::Midi,
                            RuntimeOperation::MidiMessage,
                            None,
                            None,
                        );
                        self.append_presentations(&mut output);
                    }
                }
            }
        }
        self.sequenced_at = step_stamp;
        self.ingest_stamp = outer_stamp;
        self.append_ingested_presentations(
            &mut output,
            received_snapshot || self.last_snapshot_revision != previous_snapshot_revision,
        );
        Ok(output)
    }

    /// Latches a host adapter failure; the last good state stays presented.
    pub(super) fn latch_adapter_failure(
        &mut self,
        error: RuntimeAdapterError,
        domain: RuntimeErrorDomain,
        operation: RuntimeOperation,
        request_id: Option<String>,
        revision: Option<u64>,
    ) {
        let error = error.into_metadata(
            domain,
            operation,
            RuntimeRecovery::RetainLastGood,
            request_id,
            revision,
        );
        self.latch_error(error);
    }

    /// Latches a musical event, pad hit or tempo anchor the audio adapter refused.
    fn latch_musical_failure(
        &mut self,
        sent: Result<(), RuntimeAdapterError>,
        output: &mut RuntimeIngest,
    ) {
        if let Err(error) = sent {
            self.latch_adapter_failure(
                error,
                RuntimeErrorDomain::Audio,
                RuntimeOperation::MusicalEvent,
                None,
                None,
            );
            self.append_presentations(output);
        }
    }

    fn append_ingested_presentations(
        &mut self,
        output: &mut RuntimeIngest,
        received_snapshot: bool,
    ) {
        if received_snapshot {
            self.append_presentations(output);
        } else {
            self.append_status(output);
        }
    }
}
