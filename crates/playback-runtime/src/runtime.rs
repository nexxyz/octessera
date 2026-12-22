use crate::protocol::{
    HostMessage, RunnerMessage, RuntimeAdapterError, RuntimeAudioCommand, RuntimeErrorMetadata,
    RuntimeOperation, RuntimePlatformRequest, RuntimeStatus, RuntimeStoreResult, SyncSource,
};
use platform_core::MusicalEvent;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::VecDeque;
use std::time::{Duration, Instant};

mod api;
#[cfg(test)]
mod default_load_tests;
mod dispatch;
mod dispatch_profile;
mod internal_note_mirror;
mod midi;
mod midi_cc_input;
mod midi_clock_out;
mod midi_control_out;
mod midi_echo;
mod midi_note_input;
mod midi_realtime_input;
mod music_first;
mod oled;
mod platform_effect_forwarding;
mod presentation;
#[cfg(test)]
mod presentation_state_tests;
#[cfg(test)]
mod preset_store_failure_tests;
mod pulse_phase;
mod request_identity;
#[cfg(test)]
pub(crate) mod restore_handoff_tests;
mod sequenced_time;
mod sounding_notes;
mod status;
#[cfg(test)]
mod system_store_aux_tests;
#[cfg(test)]
mod system_store_tests;

pub use midi_cc_input::{
    MidiControlChange, MidiControlChangeBatch, CHANNEL_PRESSURE, PITCH_BEND, POLY_PRESSURE,
};
pub use midi_note_input::MidiNote;
pub use music_first::NativeStoreRequest;

pub(super) const PPQN: f64 = 24.0;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct RuntimeIngest {
    pub messages: Vec<RunnerMessage>,
    pub follow_ups: Vec<HostMessage>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RuntimePresentationMetrics {
    pub audio_load_ratio: f32,
    pub worker_utilization: Option<f32>,
    pub missed_quantum_flash: bool,
    pub output_clipped: bool,
    /// The underruns and missed quanta in every CPU Guard mode since the miss epoch of the config
    /// the engine plays began.
    pub audio_misses: u32,
    /// The miss epoch of the config the engine plays.
    pub audio_miss_epoch: u64,
}

/// How the Audio Overload notice re-armed: for what plays now, or for the patch load or CPU Guard
/// change whose config brings the engine this miss epoch.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AudioOverloadRearm {
    Now,
    AtEpoch(u64),
}

pub enum RuntimeDispatchInput {
    HostMessage(HostMessage),
    RunnerMessages(Vec<RunnerMessage>),
}

impl RuntimeIngest {
    pub(super) fn merge(&mut self, other: Self) {
        self.messages.extend(other.messages);
        self.follow_ups.extend(other.follow_ups);
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeConfig {
    pub bpm: f64,
    pub sync_source: SyncSource,
    pub midi_clock_out_enabled: bool,
    pub midi_out_enabled: bool,
    /// Channels (one bit each) whose internal-instrument notes are copied to MIDI out: all
    /// unmuted slots under System > MIDI > Send MIDI all inst., none under MIDI inst.
    pub midi_out_internal_channels: u16,
    /// MIDI In and MIDI Out reach the same device (or the USB MIDI loop to a computer), so what
    /// Octessera sends may come straight back: incoming notes and CCs that match what it just sent
    /// are taken as echoes.
    #[serde(default = "echo_guard_default")]
    pub midi_echo_guard: bool,
}

fn echo_guard_default() -> bool {
    true
}

impl Default for RuntimeConfig {
    fn default() -> Self {
        Self {
            bpm: 120.0,
            sync_source: SyncSource::Internal,
            midi_clock_out_enabled: false,
            midi_out_enabled: true,
            midi_out_internal_channels: u16::MAX,
            midi_echo_guard: true,
        }
    }
}

pub trait CoreRunner {
    fn send(&mut self, message: HostMessage) -> Result<Vec<RunnerMessage>, String>;

    fn register_platform_request(&mut self, _request: &RuntimePlatformRequest) {}

    /// Whether a pulse-free step is due between two internal clock pulses, for LFOs that move
    /// faster than the pulses.
    fn lfo_sub_pulse_due(&self) -> bool {
        false
    }

    fn send_system_store_result(
        &mut self,
        message: HostMessage,
    ) -> Result<(Vec<RunnerMessage>, Option<RuntimeStoreResult>), String>;

    /// Ends the notes a patch load is about to replace, once its payload is known good, and
    /// returns their releases for the host to play before the load's stall.
    fn drain_before_config_load(&mut self, _message: &HostMessage) -> Vec<RunnerMessage> {
        Vec::new()
    }

    /// The runtime silenced the internal audio, which also ends a sounding sample preview.
    fn internal_audio_silenced(&mut self) {}

    /// How the Audio Overload notice re-armed since the last call, if it did.
    fn take_audio_overload_rearm(&mut self) -> Option<AudioOverloadRearm> {
        None
    }

    fn send_store_result_handoff(
        &mut self,
        message: HostMessage,
    ) -> Result<(Vec<RunnerMessage>, Option<RuntimeStoreResult>, bool), String> {
        let is_system_result = matches!(&message,
            HostMessage::RuntimeResult { result }
                if matches!(result.operation(), RuntimeOperation::StoreLoadSystem | RuntimeOperation::StoreSaveSystem));
        if is_system_result {
            let (messages, accepted) = self.send_system_store_result(message)?;
            return Ok((messages, accepted, false));
        }
        let accepted = match &message {
            HostMessage::RuntimeResult { result }
                if result.operation() == RuntimeOperation::StoreLoadDefault =>
            {
                Some(result.clone())
            }
            _ => None,
        };
        Ok((self.send(message)?, accepted, false))
    }
}

/// `at` is the host-clock instant a sequenced event should sound; `None` plays it now.
pub trait HostAdapter {
    fn now(&self) -> Instant {
        Instant::now()
    }

    fn handle_musical_event(
        &mut self,
        event: &MusicalEvent,
        at: Option<Instant>,
    ) -> Result<(), RuntimeAdapterError>;

    fn handle_tile_hit(
        &mut self,
        _hit: &crate::protocol::TileHit,
        _at: Option<Instant>,
    ) -> Result<(), RuntimeAdapterError> {
        Err(RuntimeAdapterError::operation_failed(
            "TileHit host adapter not connected".into(),
        ))
    }

    /// Anchors the internal engine's tempo clock; it never reaches MIDI out.
    fn handle_tempo_anchor(
        &mut self,
        anchor: &crate::protocol::TempoAnchor,
        at: Option<Instant>,
    ) -> Result<(), RuntimeAdapterError>;

    fn handle_platform_effect(
        &mut self,
        request: &RuntimePlatformRequest,
    ) -> Result<Vec<HostMessage>, RuntimeAdapterError>;

    fn acknowledge_restored_state(&mut self) -> Result<(), RuntimeAdapterError> {
        Ok(())
    }

    fn handle_audio_command(
        &mut self,
        command: &RuntimeAudioCommand,
    ) -> Result<(), RuntimeAdapterError>;

    fn handle_midi_message(
        &mut self,
        bytes: &[u8],
        at: Option<Instant>,
    ) -> Result<(), RuntimeAdapterError>;

    /// Sends pending note-offs now and drops other future MIDI output but clocks and the
    /// note-ons of keys kept down.
    fn flush_external_midi(&mut self) -> Result<(), RuntimeAdapterError> {
        Ok(())
    }

    fn silence_internal_audio(&mut self) -> Result<(), RuntimeAdapterError>;

    fn panic_external_midi(&mut self) -> Result<(), RuntimeAdapterError>;
}

#[derive(Clone, Debug, PartialEq)]
pub struct PlaybackRuntime {
    config: RuntimeConfig,
    pulse_phase: pulse_phase::PulsePhase,
    /// The runtime time of the next Clock Out clock while the transport rests.
    idle_next_clock: Option<Duration>,
    /// The stamp of the last clock a playing transport sent.
    last_clock_at: Option<Instant>,
    now: Duration,
    clock_anchor: Option<(Instant, Duration)>,
    sequenced_at: Option<Instant>,
    /// The stamp of the pulse the messages being ingested start at, which `now` stands for; a
    /// sequenced event's offset from it is its place after that pulse.
    ingest_stamp: Option<Instant>,
    sequenced_delay: Duration,
    last_good_status: Option<RuntimeStatus>,
    presented_status: Option<RuntimeStatus>,
    last_good_snapshot: Option<Value>,
    presented_snapshot: Option<Value>,
    latched_errors: Vec<RuntimeErrorMetadata>,
    /// Retried saves whose failure was latched once; their retries stay unlatched until that
    /// save works again.
    shown_save_failures: Vec<RuntimeOperation>,
    processed_result_keys: Vec<(bool, RuntimeOperation, Option<String>, Option<u64>)>,
    last_snapshot_revision: u64,
    scheduled_note_offs: VecDeque<ScheduledMidiMessage>,
    scheduled_note_offs_dirty: bool,
    sounding_notes: sounding_notes::SoundingNotes,
    mirrored_held_notes: internal_note_mirror::MirroredHeldNotes,
    sent_midi_notes: midi_echo::SentMidiNotes,
    /// The most significant bits of the pitch bend each MIDI channel is about to send.
    bend_msb: [u8; 16],
    /// The last pitch bend each MIDI channel was given while MIDI out was off, sent once it is on.
    held_bends: [Option<u16>; 16],
    /// The key of the poly pressure each MIDI channel is about to send.
    poly_key: [u8; 16],
    /// The same for an internal slot's bend a mirrored copy is made of.
    internal_bend_msb: [u8; 16],
    /// Each channel's internal slot's bend, and the bend MIDI out was last given for it.
    internal_bend: [u16; 16],
    mirrored_bend: [u16; 16],
    /// When MIDI In last sent Active Sensing (`0xFE`); `None` until it does and after its keys
    /// were let up for its silence.
    active_sensing_at: Option<Instant>,
    /// The MIDI In note whose reply is being sent; what passes it on to MIDI out has its key and
    /// velocity.
    relaying_note: Option<MidiNote>,
    /// The keyboard control (bend, pressure, CC) being passed on, as for `relaying_note`.
    relaying_control: Option<MidiControlChange>,
    request_next_snapshot: bool,
    next_request_id: u64,
    oled: oled::RuntimeOled,
    /// The engine's last reported underrun and missed-quantum count and its epoch, what the Audio
    /// Overload notice waits for since it last re-armed, whether a miss still has to reach the
    /// runner, and whether the host refused a full audio config since the runtime last took the
    /// runner's re-arm.
    audio_misses: u32,
    audio_miss_epoch: u64,
    audio_miss_watch: oled::AudioMissWatch,
    audio_miss_unshown: bool,
    audio_config_refused: bool,
    dispatch_profile: Option<dispatch_profile::RuntimeDispatchProfile>,
}

impl PlaybackRuntime {
    pub(super) fn reset_pulse_phase(&mut self) {
        self.pulse_phase.reset();
    }
}

#[derive(Clone, Debug, PartialEq)]
struct ScheduledMidiMessage {
    due_at: Duration,
    at: Option<Instant>,
    bytes: [u8; 3],
    /// Ends a Send MIDI copy of an internal note rather than a MIDI note.
    mirrored: bool,
}
