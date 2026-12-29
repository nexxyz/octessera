use super::{
    DrumParamId, DspRuntimeConfig, FmParamId, FxParamId, GlideUnisonParamId, PluckParamId,
    PreparedAudioConfig, PreparedFxBusSlot, PreparedGlobalFxSlot, PreparedInstrumentSlot,
    PreparedInstrumentsConfig, PreparedMomentaryFxStart, PreparedMomentaryFxUpdate,
    SampleBankConfig, SampleBankParamId, SampleBuffer, SynthParamId, TempoAnchor, VibratoParamId,
    VoiceStealingMode,
};
use std::sync::mpsc::SyncSender;
use std::time::{Duration, Instant};

#[derive(Clone)]
pub enum EngineEvent {
    /// Silences every voice and fences the musical events: the queue discards every note, pad
    /// hit, Cc and tempo anchor sent before it that the audio thread has not taken yet.
    AllNotesOff,
    NoteOn {
        instrument_slot: u8,
        note: u8,
        velocity: u8,
        duration_ms: u32,
        at: Option<Instant>,
    },
    PadHit {
        instrument_slot: u8,
        voice: u8,
        pad: u8,
        pitch_cents: i16,
        velocity: u8,
        /// When a Sampler lets the hit go by itself; None for a release or the sample's end.
        duration_ms: Option<u32>,
        at: Option<Instant>,
    },
    /// The voices `pad` started on a Sampler, or `voice`'s hits of `pad` on a Drum, let go.
    PadRelease {
        instrument_slot: u8,
        voice: u8,
        pad: u8,
        at: Option<Instant>,
    },
    NoteOff {
        instrument_slot: u8,
        note: u8,
        at: Option<Instant>,
    },
    Cc {
        instrument_slot: u8,
        controller: u8,
        value: u8,
        at: Option<Instant>,
    },
    /// The runner's clock for the engine tempo clock, placed on its frame like a note; it never
    /// reaches MIDI out.
    TempoAnchor {
        anchor: TempoAnchor,
        at: Option<Instant>,
    },
    SetPreparedInstruments {
        generation: u64,
        config: PreparedInstrumentsConfig,
    },
    SetPreparedAudioConfig {
        generation: u64,
        config: PreparedAudioConfig,
    },
    SetPreparedSampleBank {
        instrument_slot: u8,
        generation: u64,
        bank: SampleBankConfig,
    },
    SetPreparedInstrumentOwner {
        instrument_slot: u8,
        generation: u64,
        config: PreparedInstrumentSlot,
        sample_bank: Option<SampleBankConfig>,
    },
    PreviewSample {
        instrument_slot: u8,
        generation: u64,
        buffer: SampleBuffer,
        velocity: u8,
    },
    SetVoiceStealingMode {
        generation: u64,
        mode: VoiceStealingMode,
    },
    SetDspConfig {
        generation: u64,
        config: DspRuntimeConfig,
    },
    SetMasterVolume {
        generation: u64,
        volume_pct: f32,
    },
    SetInstrumentMixer {
        instrument_slot: u8,
        generation: u64,
        volume_pct: Option<f32>,
        pan_pos: Option<usize>,
    },
    SetFxBusMixer {
        bus_index: u8,
        generation: u64,
        pan_pos: Option<usize>,
        volume_pct: Option<f32>,
    },
    SetSynthParam {
        instrument_slot: u8,
        generation: u64,
        param: SynthParamId,
        value: f32,
    },
    SetFmParam {
        instrument_slot: u8,
        generation: u64,
        param: FmParamId,
        value: f32,
    },
    SetPluckParam {
        instrument_slot: u8,
        generation: u64,
        param: PluckParamId,
        value: f32,
    },
    SetDrumParam {
        instrument_slot: u8,
        voice: u8,
        generation: u64,
        param: DrumParamId,
        value: f32,
    },
    SetSampleBankParam {
        instrument_slot: u8,
        generation: u64,
        param: SampleBankParamId,
        value: f32,
    },
    SetVibratoParam {
        instrument_slot: u8,
        generation: u64,
        param: VibratoParamId,
        value: f32,
    },
    SetGlideUnisonParam {
        instrument_slot: u8,
        generation: u64,
        param: GlideUnisonParamId,
        value: f32,
    },
    SetFxBusParam {
        bus_index: u8,
        slot_index: u8,
        generation: u64,
        param: FxParamId,
        value: f32,
    },
    SetPreparedFxBusSlot {
        bus_index: u8,
        slot_index: u8,
        generation: u64,
        config: PreparedFxBusSlot,
    },
    SetGlobalFxParam {
        slot_index: u8,
        generation: u64,
        param: FxParamId,
        value: f32,
    },
    SetPreparedGlobalFxSlot {
        slot_index: u8,
        generation: u64,
        config: PreparedGlobalFxSlot,
    },
    PreparedMomentaryFxStart {
        config: PreparedMomentaryFxStart,
    },
    MomentaryFxUpdate(PreparedMomentaryFxUpdate),
    MomentaryFxStop {
        epoch: u64,
    },
    ProbeMark {
        sent_at: Instant,
        report_tx: SyncSender<u128>,
    },
}

/// Every event crosses the engine queue by value; a variant that grows it shows here.
const _: () = assert!(std::mem::size_of::<EngineEvent>() == 648);

impl EngineEvent {
    /// How long a sample preview sounds; `None` for every other event.
    pub fn preview_duration(&self) -> Option<Duration> {
        match self {
            Self::PreviewSample { buffer, .. } => Some(buffer.duration()),
            _ => None,
        }
    }
}
