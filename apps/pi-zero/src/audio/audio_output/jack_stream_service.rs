use super::AudioManager;
use crate::audio_stream_health::AudioStreamStatus;

impl AudioManager {
    /// Lets go of the playing engine once the Jack stream is lost; true on that step, which
    /// silences it.
    pub(crate) fn detach_audio_if_lost(&mut self) -> bool {
        self.jack_stream.detach_if_lost()
    }

    pub(crate) fn report_runtime_terminal_diagnostics(&self) {
        self.jack_stream.report_runtime_terminal();
    }

    pub(crate) fn required_jack_runtime_status(&self) -> AudioStreamStatus {
        self.jack_stream.runtime_status()
    }
}
