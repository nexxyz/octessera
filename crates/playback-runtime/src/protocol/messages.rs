use super::{
    RuntimeAudioCommand, RuntimePlatformEffect, RuntimeStatus, RuntimeStoreResult, SyncSource,
};
use crate::oled_frame::OledPresentationInput;
use crate::runtime::RuntimeConfig;
use platform_core::MusicalEvent;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::time::{Duration, Instant};

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
/// A pad playing its instrument voice: a Drum kit voice or a Sampler sample slot, pitched by the
/// pad's stamped offset, at a velocity from 1 to 127.
pub struct PadHit {
    pub instrument_slot: u8,
    pub voice: u8,
    pub pad: u8,
    pub pitch_cents: i16,
    pub velocity: u8,
    /// When a Sampler lets the pad go by itself; None until its release or the sample's end.
    pub length_ms: Option<u32>,
    /// The General MIDI note System > MIDI > Send MIDI: all inst. copies this hit to.
    pub midi_note: u8,
}

/// What a pad of a Drum or Sampler slot does.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(
    tag = "type",
    rename_all = "snake_case",
    rename_all_fields = "camelCase"
)]
pub enum PadEvent {
    Hit(PadHit),
    /// Lets go the voices the pad started on a Sampler, or its hits of that Drum kit voice.
    Release {
        instrument_slot: u8,
        voice: u8,
        pad: u8,
    },
}

/// Where the runner's 24-PPQN clock is, for the engine's tempo clock, at the time the message
/// sounds: `pulse` sounds then. A snap puts the engine's pulse there (Start, Continue, a
/// relocate); a follow, on each bar while playing, leaves it and lets a small error fold into
/// the next bar; a tempo anchor moves only the tempo (a retime). The tempo is the one everything
/// timed in notes plays at. It never reaches MIDI out.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum TempoAnchor {
    Snap { bpm: f64, pulse: u64 },
    Follow { bpm: f64, pulse: u64 },
    Tempo { bpm: f64 },
}

impl TempoAnchor {
    /// The anchor as the internal engine takes it, for its tempo clock at `at`.
    pub fn engine_event(
        self,
        at: Option<std::time::Instant>,
    ) -> realtime_engine::synth::EngineEvent {
        use realtime_engine::synth::TempoAnchor as Engine;
        let anchor = match self {
            Self::Snap { bpm, pulse } => Engine::Snap {
                bpm: bpm as f32,
                pulse: pulse as f64,
            },
            Self::Follow { bpm, pulse } => Engine::Follow {
                bpm: bpm as f32,
                pulse: pulse as f64,
            },
            Self::Tempo { bpm } => Engine::Tempo { bpm: bpm as f32 },
        };
        realtime_engine::synth::EngineEvent::TempoAnchor { anchor, at }
    }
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
    /// A Control Change, pitch bend or channel pressure from the selected MIDI In;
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
        /// The OLED side of the runner's snapshot, for the runtime to draw; the hosts get the
        /// drawn frame instead.
        #[serde(skip)]
        oled: Option<Box<OledPresentationInput>>,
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
    PadEvents {
        events: Vec<PadEvent>,
    },
    TempoAnchor {
        anchor: TempoAnchor,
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
    /// MIDI To or USB To moves the MIDI ports next: the Gate note-offs still waiting go
    /// out now, on the port their notes went to.
    SendWaitingMidiNoteOffs,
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
