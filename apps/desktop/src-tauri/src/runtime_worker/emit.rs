use super::{encode_runtime_responses, RuntimeWorker, RUNTIME_MESSAGES_EVENT};
use crate::audio_thread::OutputReport;
use crate::host_adapter::AppExit;
use playback_runtime::{
    HostMessage, RunnerMessage, RuntimeErrorCode, RuntimeErrorDomain, RuntimeErrorFacts,
    RuntimeIngest, RuntimeOperation,
};
use serde_json::Value;
#[cfg(debug_assertions)]
use std::time::Instant;
use tauri::Emitter;

/// Where the worker's message batches go, and who closes the app after a shutdown request. Only
/// the worker's thread emits while it runs, and Tauri keeps one thread's events in order, so the
/// UI applies each batch as it arrives.
pub(crate) trait RuntimeEmitter: Send + Sync {
    fn emit_runtime_messages(&self, messages: Vec<Value>) -> Result<(), String>;
    fn exit_app(&self, exit: AppExit);
}

impl RuntimeEmitter for tauri::AppHandle {
    fn emit_runtime_messages(&self, messages: Vec<Value>) -> Result<(), String> {
        self.emit(RUNTIME_MESSAGES_EVENT, messages)
            .map_err(|e| format!("failed to emit runtime messages: {e}"))
    }

    fn exit_app(&self, exit: AppExit) {
        match exit {
            AppExit::Quit => self.exit(0),
            AppExit::Relaunch => self.restart(),
        }
    }
}

impl RuntimeWorker {
    pub(super) fn handle_error(&mut self, err: String) {
        self.handle_typed_error(RuntimeErrorFacts::new(
            RuntimeErrorDomain::Runtime,
            RuntimeErrorCode::OperationFailed,
            RuntimeOperation::RuntimeDispatch,
            Some(err),
        ));
    }

    pub(super) fn handle_typed_error(&mut self, error: RuntimeErrorFacts) {
        match self
            .playback
            .recover_from_facts(error, &mut self.runner, &mut self.adapter)
        {
            Ok(output) => {
                if let Err(error) = self.emit_runtime_output(output) {
                    eprintln!("failed to emit runtime recovery: {error}");
                }
            }
            Err(error) => eprintln!("runtime recovery failed: {error}"),
        }
    }

    pub(super) fn handle_emission_error(&mut self, error: String) {
        self.playback.latch_facts(RuntimeErrorFacts::new(
            RuntimeErrorDomain::Runtime,
            RuntimeErrorCode::OperationFailed,
            RuntimeOperation::RuntimeEmission,
            Some(error),
        ));
    }

    pub(super) fn handle_persistence_error(&mut self, error: String) {
        self.playback.latch_facts(RuntimeErrorFacts::new(
            RuntimeErrorDomain::Storage,
            RuntimeErrorCode::OperationFailed,
            RuntimeOperation::Persistence,
            Some(error),
        ));
    }

    pub(super) fn emit_runtime_output(&mut self, output: RuntimeIngest) -> Result<(), String> {
        self.observe_accepted_snapshot_revision();
        self.adapter.submit_recording_frames(&self.playback)?;
        if let Err(error) = self.emit_runner_messages(output.messages) {
            self.handle_emission_error(error);
            return Ok(());
        }
        for follow_up in output.follow_ups {
            let output = self.playback.dispatch(
                playback_runtime::RuntimeDispatchInput::HostMessage(follow_up),
                &mut self.runner,
                &mut self.adapter,
            )?;
            self.emit_runtime_output(output)?;
        }
        if let Some(result) = self.adapter.poll_recording_status() {
            let output = self.playback.dispatch(
                playback_runtime::RuntimeDispatchInput::HostMessage(HostMessage::RuntimeResult {
                    result,
                }),
                &mut self.runner,
                &mut self.adapter,
            )?;
            self.emit_runtime_output(output)?;
        }
        Ok(())
    }

    pub(super) fn poll_audio_failures(&mut self) {
        while let Ok(failure) = self.audio_failure_rx.try_recv() {
            self.handle_typed_error(failure.facts);
        }
        while let Ok(report) = self.output_report_rx.try_recv() {
            match report {
                OutputReport::PlaysAgain => self
                    .playback
                    .clear_error(playback_runtime::RuntimeOperation::AudioThread),
                OutputReport::Status(result) => {
                    let status = HostMessage::RuntimeResult { result };
                    if let Err(error) = self.dispatch_host_status(Some(status)) {
                        self.handle_error(error);
                    }
                }
            }
        }
    }

    pub(super) fn emit_runner_messages(
        &mut self,
        responses: Vec<RunnerMessage>,
    ) -> Result<(), String> {
        #[cfg(debug_assertions)]
        let started_at = Instant::now();
        let values = encode_runtime_responses(responses)?;
        if values.is_empty() {
            self.maybe_exit_after_shutdown_request();
            #[cfg(debug_assertions)]
            self.perf.record_emit(started_at.elapsed());
            return Ok(());
        }
        self.emitter.emit_runtime_messages(values)?;
        self.playback
            .clear_error(playback_runtime::RuntimeOperation::RuntimeEmission);
        self.maybe_exit_after_shutdown_request();
        #[cfg(debug_assertions)]
        self.perf.record_emit(started_at.elapsed());
        Ok(())
    }

    fn maybe_exit_after_shutdown_request(&mut self) {
        let Some((exit, shown_for)) = self.adapter.take_app_exit() else {
            return;
        };
        self.closing = true;
        let emitter = self.emitter.clone();
        std::thread::spawn(move || {
            std::thread::sleep(shown_for);
            emitter.exit_app(exit);
        });
    }
}
