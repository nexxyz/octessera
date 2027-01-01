use super::{run_command_batch, BatchStep, RuntimeWorker, WorkerCommand};
use crate::audio_thread::OutputRequest;
use playback_runtime::oled_frame::{OLED_HEIGHT, OLED_WIDTH};
use playback_runtime::{HostMessage, PlaybackRuntime, RunnerMessage};
use std::sync::mpsc::Receiver;
use std::time::Instant;

impl RuntimeWorker {
    pub(super) fn is_internal_playing(&self) -> bool {
        super::is_internal_playing(&self.playback)
    }

    fn is_transport_playing(&self) -> bool {
        self.playback.last_status().is_some_and(|status| {
            status.transport == playback_runtime::RuntimeTransportState::Playing
        })
    }

    pub(super) fn handle_command_batch(
        &mut self,
        first: WorkerCommand,
        rx: &Receiver<WorkerCommand>,
    ) {
        let errors = run_command_batch(first, rx, |step| match step {
            BatchStep::Command(command) => self.handle_command(command),
            BatchStep::Advance if self.is_internal_playing() && !self.closing => {
                self.maybe_advance()
            }
            BatchStep::Advance => Ok(()),
        });
        for error in errors {
            self.handle_error(error);
        }
    }

    pub(super) fn handle_ready_commands(&mut self, rx: &Receiver<WorkerCommand>) {
        if let Ok(first) = rx.try_recv() {
            self.handle_command_batch(first, rx);
        }
    }

    pub(super) fn dispatch_host_status(
        &mut self,
        status: Option<HostMessage>,
    ) -> Result<(), String> {
        if let Some(status) = status {
            let output = self.playback.dispatch(
                playback_runtime::RuntimeDispatchInput::HostMessage(status),
                &mut self.runner,
                &mut self.adapter,
            )?;
            self.emit_runtime_output(output)?;
        }
        Ok(())
    }

    fn handle_command_while_closing(&mut self, command: WorkerCommand) -> Result<(), String> {
        match command {
            WorkerCommand::Dispatch(_, reply) => {
                let _ = reply.send(Ok(()));
                Ok(())
            }
            WorkerCommand::PrepareExit(done) => {
                let result = self.prepare_for_exit();
                let _ = done.send(());
                result
            }
            _ => Ok(()),
        }
    }

    pub(super) fn handle_command(&mut self, command: WorkerCommand) -> Result<(), String> {
        if self.closing {
            return self.handle_command_while_closing(command);
        }
        #[cfg(debug_assertions)]
        let started_at = Instant::now();
        let was_internal_playing = self.is_internal_playing();
        let was_playing = self.is_transport_playing();
        match command {
            WorkerCommand::Dispatch(message, reply) => {
                let starts_ui = matches!(message, HostMessage::TransportPulseStep { .. });
                let output = self.playback.dispatch(
                    playback_runtime::RuntimeDispatchInput::HostMessage(message),
                    &mut self.runner,
                    &mut self.adapter,
                );
                let result = output.and_then(|mut output| {
                    if starts_ui {
                        include_shown_oled_frame(&self.playback, &mut output.messages);
                    }
                    self.emit_runtime_output(output)
                });
                let _ = reply.send(result.clone());
                result?;
            }
            WorkerCommand::NativeMidiRealtime(bytes, received_at) => {
                let output = self.handle_midi_realtime(bytes, received_at)?;
                self.emit_runtime_output(output)?;
            }
            WorkerCommand::NativeMidiControlChange(change) => {
                let output = self.playback.dispatch(
                    playback_runtime::RuntimeDispatchInput::HostMessage(change.into()),
                    &mut self.runner,
                    &mut self.adapter,
                )?;
                self.emit_runtime_output(output)?;
            }
            WorkerCommand::NativeMidiNote(note) => {
                let output = self.playback.dispatch(
                    playback_runtime::RuntimeDispatchInput::HostMessage(note.into()),
                    &mut self.runner,
                    &mut self.adapter,
                )?;
                self.emit_runtime_output(output)?;
            }
            WorkerCommand::MidiInputReconnected(id, connected) => {
                let status = self.adapter.midi_input_reconnected(&id, connected);
                self.dispatch_host_status(status)?;
            }
            WorkerCommand::MidiOutputsListed(listed) => {
                let status = self.adapter.midi_outputs_listed(&listed);
                self.dispatch_host_status(status)?;
            }
            WorkerCommand::PresentationMetrics(metrics) => {
                let output = self
                    .playback
                    .update_presentation_metrics(metrics, Instant::now());
                self.emit_runtime_output(output)?;
            }
            WorkerCommand::PrepareExit(done) => {
                let result = self.prepare_for_exit();
                let _ = done.send(());
                result?;
            }
        }
        if !was_playing && self.is_transport_playing() {
            self.adapter.audio.request_output(OutputRequest::Reopen);
        }
        let is_internal_playing = self.is_internal_playing();
        restart_advance_clock_on_play_change(
            &mut self.last_advance_at,
            was_internal_playing,
            is_internal_playing,
            Instant::now(),
        );
        self.last_ui_refresh_at = Instant::now();
        #[cfg(debug_assertions)]
        self.perf.record_command(started_at.elapsed());
        Ok(())
    }
}

/// A change between internal play and rest restarts the advance clock, so Resume plays none of
/// the time spent at rest; other commands leave it running for scheduled MIDI ends.
pub(super) fn restart_advance_clock_on_play_change(
    last_advance_at: &mut Instant,
    was_internal_playing: bool,
    is_internal_playing: bool,
    now: Instant,
) {
    if was_internal_playing != is_internal_playing {
        *last_advance_at = now;
    }
}

/// The runtime sends a frame only when it changes, so the answer to the UI's start request also
/// carries the frame on show: a window that starts listening after that frame went out still has it.
pub(super) fn include_shown_oled_frame(
    playback: &PlaybackRuntime,
    messages: &mut Vec<RunnerMessage>,
) {
    let revision = playback.oled_frame_revision();
    let Some(snapshot_at) = messages.iter().position(|message| {
        matches!(message, RunnerMessage::Snapshot { snapshot, .. }
            if snapshot.get("oledFrameRevision").and_then(serde_json::Value::as_u64) == Some(revision))
    }) else {
        return;
    };
    if messages
        .iter()
        .any(|message| matches!(message, RunnerMessage::OledFrame { .. }))
    {
        return;
    }
    let Some(pixels) = playback.last_oled_frame() else {
        return;
    };
    messages.insert(
        snapshot_at,
        RunnerMessage::OledFrame {
            revision,
            width: OLED_WIDTH,
            height: OLED_HEIGHT,
            format: "rgb565be".into(),
            pixels: pixels.to_vec(),
        },
    );
}
