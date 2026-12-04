use super::{AudioManager, AudioSink};
use crate::audio_route::AudioRouteStatus;
use crate::audio_stream_health::AudioStreamStatus;

impl AudioManager {
    /// Lets go of the playing engine once the Jack stream is lost; true on that step, which
    /// silences it.
    pub(crate) fn detach_audio_if_lost(&mut self) -> bool {
        let detached = self.jack_recovery.detach_if_lost();
        crate::audio_route::set_status(
            &self.route_registry,
            AudioSink::Jack,
            match self.jack_recovery.device_status() {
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
