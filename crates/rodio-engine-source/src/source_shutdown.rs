use super::{
    source_worker_reaper, EngineSource, RetiredAudioItem, RetirementStore, SourceShutdownEnvelope,
};
use crossbeam_channel::Sender;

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
        let RetirementStore {
            retired_tx,
            backlog,
            ..
        } = self.retirement.take();
        let envelope = SourceShutdownEnvelope {
            backlog,
            retirement: None,
            source_state: Some(self.source_owned_drop_state(retired_tx)),
        };
        match shutdown_tx.try_send(envelope) {
            Ok(()) => {}
            Err(error) => source_worker_reaper::abort_failed_shutdown_handoff(error),
        }
    }

    fn source_owned_drop_state(
        &mut self,
        retired_tx: Sender<RetiredAudioItem>,
    ) -> crate::SourceOwnedDropState {
        crate::SourceOwnedDropState {
            engine: self.engine.take(),
            control_rx: self.control_rx.take(),
            buf: self.buf.take(),
            left_buf: self.left_buf.take(),
            right_buf: self.right_buf.take(),
            load_tx: self.load_tx.take(),
            retired_tx: Some(retired_tx),
            mirror_producers: std::mem::take(&mut self.mirror_producers),
            late_timed_events: self.timed.late_events.take(),
            #[cfg(feature = "routing-tree-executor")]
            worker_runtime: self.worker_state.take_runtime(),
            #[cfg(test)]
            drop_probe: self.source_owned_drop_probe.take(),
        }
    }
}
