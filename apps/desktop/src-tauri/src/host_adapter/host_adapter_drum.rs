use super::DesktopPlaybackHostAdapter;
use playback_runtime::{PadEvent, RuntimeAdapterError, RuntimeOperation};

impl DesktopPlaybackHostAdapter {
    pub(super) fn handle_runtime_pad_event(
        &mut self,
        event: &PadEvent,
        at: Option<std::time::Instant>,
    ) -> Result<(), RuntimeAdapterError> {
        self.send_engine_event(event.engine_event(at)?, RuntimeOperation::MusicalEvent)
    }
}
