use super::RuntimeWorker;

impl RuntimeWorker {
    /// Builds a waiting Factory load, then writes the pending default save, and the newer one it kept
    /// waiting in the runner, and finishes a recording even when that work failed.
    pub(super) fn prepare_for_exit(&mut self) -> Result<(), String> {
        let deferred_work = self.apply_deferred_work_for_exit();
        match self
            .adapter
            .write_held_default_save(&mut self.playback, &mut self.runner)
        {
            Ok(outputs) => {
                for output in outputs {
                    if let Err(error) = self.emit_runtime_output(output) {
                        eprintln!("failed to emit the exit save result: {error}");
                    }
                }
            }
            Err(error) => self.handle_persistence_error(error),
        }
        if let Err(error) = self.adapter.finish_for_exit() {
            self.handle_persistence_error(error);
        }
        deferred_work
    }

    fn apply_deferred_work_for_exit(&mut self) -> Result<(), String> {
        let runner_messages = self.runner.flush_pending_deferred_work_now()?;
        if !runner_messages.is_empty() {
            let output = self.playback.dispatch_runner_messages(
                runner_messages,
                &mut self.runner,
                &mut self.adapter,
            )?;
            self.emit_runtime_output(output)?;
        }
        Ok(())
    }
}
