use super::{AudioManager, AudioSink};
use crate::audio_route::AudioRouteStatus;
use crate::audio_stream_health::AudioStreamStatus;

impl AudioManager {
    /// Moves the Jack stream's recovery on; true when it let go of the playing engine, which
    /// silences it.
    pub(crate) fn recover_audio_if_due(&mut self) -> bool {
        let load_rx = &self.load_rx;
        let reset_pending = &mut self.load_status_reset_pending;
        let detached = self.jack_recovery.recover_if_due_with(
            || {
                if !*reset_pending {
                    if let Some(load_rx) = load_rx.as_ref() {
                        while load_rx.try_recv().is_ok() {}
                    }
                    *reset_pending = true;
                }
            },
            Some(self.load_tx.clone()),
        );
        let status = self.jack_recovery.device_status();
        if status == AudioStreamStatus::Healthy {
            self.load_status_reset_pending = false;
        }
        crate::audio_route::set_status(
            &self.route_registry,
            AudioSink::Jack,
            match status {
                AudioStreamStatus::Healthy => AudioRouteStatus::Active,
                AudioStreamStatus::Recovering => AudioRouteStatus::Waiting,
                AudioStreamStatus::Terminal => AudioRouteStatus::Faulted,
            },
        );
        detached
    }

    pub(crate) fn report_runtime_terminal_diagnostics(&self) {
        self.jack_recovery.report_runtime_terminal();
    }

    pub(crate) fn required_jack_runtime_status(&self) -> AudioStreamStatus {
        self.jack_recovery.runtime_status()
    }
}
