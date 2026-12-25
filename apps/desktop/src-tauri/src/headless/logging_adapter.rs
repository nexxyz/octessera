use crate::host_adapter::DesktopPlaybackHostAdapter;
use playback_runtime::{
    HostAdapter, HostMessage, MusicalEvent, PadEvent, RuntimeAdapterError, RuntimeAudioCommand,
    RuntimePlatformRequest, TempoAnchor,
};

/// A note-on or tile hit as it reached the engine, before the session stamps its time.
pub(super) struct HeardEvent {
    pub(super) slot: u8,
    pub(super) note: u8,
    pub(super) voice: Option<u8>,
    pub(super) velocity: u8,
    pub(super) pitch_cents: i16,
}

/// The desktop host adapter, unchanged, plus a record of what it was asked to play.
/// The session's clock is the rendered audio, so wall-clock event stamps are dropped and the
/// host's now is the session's start plus the audio rendered since.
pub(super) struct LoggingAdapter {
    pub(super) inner: DesktopPlaybackHostAdapter,
    pub(super) now: std::time::Instant,
    pub(super) heard: Vec<HeardEvent>,
    /// MIDI out messages, in send order.
    pub(super) midi: Vec<Vec<u8>>,
}

impl HostAdapter for LoggingAdapter {
    fn now(&self) -> std::time::Instant {
        self.now
    }

    fn handle_musical_event(
        &mut self,
        event: &MusicalEvent,
        _at: Option<std::time::Instant>,
    ) -> Result<(), RuntimeAdapterError> {
        if let MusicalEvent::NoteOn {
            channel,
            note,
            velocity,
            ..
        } = event
        {
            self.heard.push(HeardEvent {
                slot: *channel,
                note: *note,
                voice: None,
                velocity: *velocity,
                pitch_cents: 0,
            });
        }
        self.inner.handle_musical_event(event, None)
    }

    fn handle_pad_event(
        &mut self,
        event: &PadEvent,
        _at: Option<std::time::Instant>,
    ) -> Result<(), RuntimeAdapterError> {
        if let PadEvent::Hit(hit) = event {
            self.heard.push(HeardEvent {
                slot: hit.instrument_slot,
                note: hit.tile,
                voice: Some(hit.voice),
                velocity: hit.velocity,
                pitch_cents: hit.pitch_cents,
            });
        }
        self.inner.handle_pad_event(event, None)
    }

    fn handle_tempo_anchor(
        &mut self,
        anchor: &TempoAnchor,
        _at: Option<std::time::Instant>,
    ) -> Result<(), RuntimeAdapterError> {
        self.inner.handle_tempo_anchor(anchor, None)
    }

    fn handle_platform_effect(
        &mut self,
        request: &RuntimePlatformRequest,
    ) -> Result<Vec<HostMessage>, RuntimeAdapterError> {
        self.inner.handle_platform_effect(request)
    }

    fn acknowledge_restored_state(&mut self) -> Result<(), RuntimeAdapterError> {
        self.inner.acknowledge_restored_state()
    }

    fn handle_audio_command(
        &mut self,
        command: &RuntimeAudioCommand,
    ) -> Result<(), RuntimeAdapterError> {
        self.inner.handle_audio_command(command)
    }

    fn handle_midi_message(
        &mut self,
        bytes: &[u8],
        _at: Option<std::time::Instant>,
    ) -> Result<(), RuntimeAdapterError> {
        self.midi.push(bytes.to_vec());
        self.inner.handle_midi_message(bytes, None)
    }

    fn silence_internal_audio(&mut self) -> Result<(), RuntimeAdapterError> {
        self.inner.silence_internal_audio()
    }

    fn panic_external_midi(&mut self) -> Result<(), RuntimeAdapterError> {
        self.inner.panic_external_midi()
    }
}
