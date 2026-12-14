use super::{
    RuntimeAudioCommand, RuntimePlatformEffect, RuntimeStatus, RuntimeStoreResult, SyncSource,
};
use crate::runtime::RuntimeConfig;
use platform_core::MusicalEvent;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::time::{Duration, Instant};

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
/// A grid tile playing an instrument voice: a Drum kit voice or a Sampler sample slot,
/// pitched by the tile's stamped offset. Velocity 0 releases the voices that tile started on a
/// Sampler, and fades out a Drum slot's hits of that kit voice's pitch.
pub struct TileHit {
    pub instrument_slot: u8,
    pub voice: u8,
    pub tile: u8,
    pub pitch_cents: i16,
    pub velocity: u8,
    /// The General MIDI note System > MIDI > Send MIDI: all inst. copies this hit to.
    pub midi_note: u8,
}

/// When a clock read's clocks arrived: its first `at`, each next one `apart` after the one
/// before. Clocks a host read together arrived together, `apart` zero.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ClockArrival {
    pub at: Instant,
    pub apart: Duration,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum HostMessage {
    DeviceInput {
        input: Value,
        #[serde(default, rename = "requestSnapshot")]
        request_snapshot: Option<bool>,
    },
    PresentedRuntimeErrorInput {
        input: Value,
    },
    TransportPulseStep {
        pulses: u32,
        source: SyncSource,
        #[serde(default, rename = "atPpqnPulse")]
        at_ppqn_pulse: Option<u64>,
        #[serde(default, rename = "requestSnapshot")]
        request_snapshot: Option<bool>,
    },
    MidiRealtimeClock {
        pulses: u32,
        #[serde(skip)]
        arrival: Option<ClockArrival>,
    },
    MidiRealtimeStart,
    MidiRealtimeContinue,
    MidiRealtimeStop,
    /// A Control Change, pitch bend, channel pressure or poly pressure from the selected MIDI In;
    /// `channel` is 0-15, see `MidiControlChange` for the expression controllers and `detail`.
    MidiControlChange {
        channel: u8,
        controller: u8,
        value: u8,
        #[serde(default)]
        detail: u8,
    },
    /// A note from the selected MIDI In; `channel` is 0-15 and velocity 0 is a note-off.
    MidiNote {
        channel: u8,
        note: u8,
        velocity: u8,
    },
    TransportStop,
    RuntimeResult {
        result: RuntimeStoreResult,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum RunnerMessage {
    Snapshot {
        snapshot: Value,
    },
    OledFrame {
        revision: u64,
        width: usize,
        height: usize,
        format: String,
        #[serde(rename = "pixelsBase64", with = "super::oled::base64_bytes")]
        pixels: Vec<u8>,
    },
    PlatformEffects {
        effects: Vec<RuntimePlatformEffect>,
    },
    MusicalEvents {
        events: Vec<MusicalEvent>,
    },
    TileHits {
        hits: Vec<TileHit>,
    },
    MidiEvents {
        events: Vec<MusicalEvent>,
    },
    /// The event messages that follow in this batch sound this long after the step's stamp.
    SequencedOffset {
        nanos: u64,
    },
    AudioCommands {
        commands: Vec<RuntimeAudioCommand>,
    },
    RuntimeStatus {
        status: RuntimeStatus,
    },
    RuntimeConfigChanged {
        config: RuntimeConfig,
    },
    PresentedRuntimeErrorDismissed,
    /// Stop's cut: the host silences the internal audio at once, as Panic does.
    SilenceInternalAudio,
}

impl RunnerMessage {
    /// What every host loads at startup before the runner builds its first menu.
    pub fn startup_store_loads() -> Self {
        Self::PlatformEffects {
            effects: vec![
                RuntimePlatformEffect::StoreLoadSystem,
                RuntimePlatformEffect::StoreLoadDefault,
                RuntimePlatformEffect::StoreListPresets,
                RuntimePlatformEffect::MidiListOutputsRequest,
                RuntimePlatformEffect::MidiListInputsRequest,
            ],
        }
    }
}
