use super::{EngineSource, SourceOwnedDropState};

impl Drop for EngineSource {
    fn drop(&mut self) {
        for producer in self.mirror_producers.iter().flatten() {
            producer.invalidate();
        }
        self.handoff_shutdown();
    }
}

impl EngineSource {
    pub(super) fn handoff_shutdown(&mut self) {
        let Some(shutdown_tx) = self.shutdown_tx.take() else {
            return;
        };
        let source_state = SourceOwnedDropState {
            retirement: self.retirement.take(),
            #[cfg(feature = "routing-tree-executor")]
            worker_runtime: self.worker_runtime.take(),
            _engine: self.engine.take(),
            _control_rx: self.control_rx.take(),
            _buffers: [self.buf.take(), self.left_buf.take(), self.right_buf.take()],
            _load_tx: self.load_tx.take(),
            _mirror_producers: std::mem::take(&mut self.mirror_producers),
            _late_timed_events: self.timed.late_events.take(),
            #[cfg(test)]
            _drop_probe: self.source_owned_drop_probe.take(),
        };
        if let Err(_unsent) = shutdown_tx.try_send(source_state) {
            std::process::abort();
        }
    }
}
