mod mixer_route;
mod sample_bank;

pub use mixer_route::MixerRoute;

pub use sample_bank::{
    SampleBankConfig, SampleBuffer, SampleLoopMode, SamplePlaybackConfig, SampleShapeConfig,
    SampleSlotConfig, SAMPLE_GAIN_MAX_PCT, SAMPLE_LOOP_FADE_MAX_MS,
};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum WaveformId {
    Sine,
    Triangle,
    Saw,
    Square,
    Pulse,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum FilterType {
    Lowpass,
    Highpass,
    Bandpass,
    Notch,
}

pub const BUS_SLOTS_PER_BUS: usize = 3;
include!(concat!(
    env!("OUT_DIR"),
    "/synth_platform_capabilities.generated.rs"
));

pub const MAX_CONTROL_EVENTS_PER_CALLBACK: usize = 256;
/// Largest pitch offset a grid tile may carry: a stamped tile tune and fine plus a followed
/// Play Transpose stay well inside four octaves.
pub const TILE_PITCH_CENTS_LIMIT: i16 = 4_800;
/// The transport tempo range; tempo-synced engine lengths clamp to it too.
pub const MIN_TEMPO_BPM: f32 = 40.0;
pub const MAX_TEMPO_BPM: f32 = 240.0;
pub const SAMPLE_VOICE_RETIREMENT_CAPACITY: usize =
    SAMPLE_VOICE_LANE_CAPACITY + (2 * MAX_CONTROL_EVENTS_PER_CALLBACK);
pub(super) const VOICE_PARTITION_COUNT: usize = 2;
const _: () = assert!(SYNTH_VOICE_LANE_CAPACITY <= (u8::MAX as usize) + 1);
const _: () = assert!(SAMPLE_VOICE_LANE_CAPACITY <= (u8::MAX as usize) + 1);
/// The top of an instrument's Max Voices row, the grid's 64 tiles: the most voices one instrument
/// ever plays in each pool, which bounds its Glide chord memory.
pub const MAX_VOICES_PER_SLOT: usize = 64;
/// An instrument's Max Voices until it is set: one row of the grid, what a scanning layer plays.
pub const SLOT_MAX_VOICES_DEFAULT: usize = 8;
const _: () = assert!(MAX_VOICES_PER_SLOT <= SYNTH_VOICE_LANE_CAPACITY);
const _: () = assert!(MAX_VOICES_PER_SLOT <= SAMPLE_VOICE_LANE_CAPACITY);

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum MomentaryFxTarget {
    Global,
    FxBus { index: usize },
    Instrument { index: usize },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VoiceStealingMode {
    None,
    Fixed32,
    Fixed64,
    AutoSoft,
    AutoBalanced,
    AutoHard,
}

impl VoiceStealingMode {
    /// Every mode, in the CPU Guard row's order.
    pub const ALL: [Self; 6] = [
        Self::Fixed32,
        Self::Fixed64,
        Self::AutoSoft,
        Self::AutoBalanced,
        Self::AutoHard,
        Self::None,
    ];

    pub const fn wire_name(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Fixed32 => "fixed32",
            Self::Fixed64 => "fixed64",
            Self::AutoSoft => "auto-soft",
            Self::AutoBalanced => "auto-balanced",
            Self::AutoHard => "auto-hard",
        }
    }

    pub fn from_wire_name(value: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|mode| mode.wire_name() == value)
    }
}

impl Serialize for VoiceStealingMode {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.wire_name())
    }
}

/// What a board's audio profile sets for one Perf. Mode, for the engine's lifetime: the render
/// loads above which CPU Guard Weak, Medium and Strong start shedding voices.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AutoStartLoads {
    pub soft_start: f32,
    pub balanced_start: f32,
    pub hard_start: f32,
}

/// Each board's start loads sit below the loads where it first underran or missed quanta in the
/// 0.9.6 load ramps, with the factory patch's bus FX: in Latency the render ratio, from 0.79 on
/// the Raspberry and 0.89 on the Orange; in Capacity the workers' utilization, from about 0.73 on
/// both. The 0.9.7 heavy-FX ramps lowered Medium: Capacity missed quanta from a worker
/// utilization of 0.60. Any miss also lowers the start load at once.
impl AutoStartLoads {
    /// The Raspberry's Latency start loads, the earliest of every board and mode.
    pub const RASPBERRY_LATENCY: Self = Self {
        soft_start: 0.76,
        balanced_start: 0.66,
        hard_start: 0.62,
    };
    /// The Orange's Latency start loads; the desktop simulator plays as the Orange there.
    pub const ORANGE_LATENCY: Self = Self {
        soft_start: 0.86,
        balanced_start: 0.76,
        hard_start: 0.72,
    };
    /// Both boards' Capacity start loads.
    pub const CAPACITY: Self = Self {
        soft_start: 0.70,
        balanced_start: 0.60,
        hard_start: 0.56,
    };
}

/// The slowest render block since the previous status, and what it handled.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct BlockPeak {
    pub ratio: f32,
    pub control_events: u64,
    pub config_events: u64,
    pub synth_voices: usize,
    pub sample_voices: usize,
}

#[derive(Clone, Copy, Debug)]
pub struct AudioLoadStatus {
    pub ratio: f32,
    pub worker_utilization: Option<f32>,
    pub missed_quantum_flash: bool,
    pub output_clipped: bool,
    pub block_ratio_p95: f32,
    pub block_ratio_max: f32,
    pub blocks: u64,
    pub control_events: u64,
    pub config_events: u64,
    pub rendered_quantums: u64,
    pub repeated_quantums: u64,
    pub dropped_quantums: u64,
    pub deadline_misses: u64,
    pub deadline_recoveries: u64,
    pub peak: BlockPeak,
    /// Voices sounding, Synth and Sampler together; while the routing tree holds the voices, the
    /// ones it last rendered.
    pub sounding_voices: usize,
    /// The voices Polyphony allows at the current load.
    pub voice_budget: usize,
    /// The underruns and missed quanta since the patch load or CPU Guard mode the engine plays
    /// began, in every CPU Guard mode.
    pub audio_misses: u32,
    /// Which patch load or CPU Guard mode `audio_misses` counts for; it changes with each.
    pub audio_miss_epoch: u32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SynthProfileSnapshot {
    pub active_synth_voices: usize,
    pub active_sample_voices: usize,
    pub active_preview_sample_voices: usize,
    pub active_momentary_fx: usize,
    pub active_bus_fx_slots: usize,
    pub active_global_fx_slots: usize,
    #[cfg(any(test, feature = "profiling"))]
    pub cumulative_voice_steals: u64,
    pub cumulative_voice_admission_drops: u64,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct EnvConfig {
    #[serde(rename = "attackMs")]
    pub attack_ms: f32,
    #[serde(rename = "decayMs")]
    pub decay_ms: f32,
    #[serde(rename = "sustainPct")]
    pub sustain_pct: f32,
    #[serde(rename = "releaseMs")]
    pub release_ms: f32,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct OscConfig {
    pub waveform: WaveformId,
    #[serde(rename = "levelPct")]
    pub level_pct: f32,
    pub octave: i32,
    #[serde(rename = "detuneCents")]
    pub detune_cents: f32,
    #[serde(rename = "pulseWidthPct")]
    pub pulse_width_pct: f32,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct FilterConfig {
    #[serde(rename = "type")]
    pub kind: FilterType,
    #[serde(rename = "cutoffHz")]
    pub cutoff_hz: f32,
    pub resonance: f32,
    #[serde(rename = "envAmountPct")]
    pub env_amount_pct: f32,
    #[serde(rename = "keyTrackingPct")]
    pub key_tracking_pct: f32,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct SynthConfig {
    pub osc1: OscConfig,
    pub osc2: OscConfig,
    pub amp: AmpConfig,
    #[serde(rename = "ampEnv")]
    pub amp_env: EnvConfig,
    pub filter: FilterConfig,
    #[serde(rename = "filterEnv")]
    pub filter_env: EnvConfig,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq)]
pub enum FmRatio {
    #[serde(rename = "0.5")]
    Half,
    #[serde(rename = "1")]
    One,
    #[serde(rename = "2")]
    Two,
    #[serde(rename = "3")]
    Three,
    #[serde(rename = "4")]
    Four,
    #[serde(rename = "5")]
    Five,
    #[serde(rename = "6")]
    Six,
    #[serde(rename = "8")]
    Eight,
}

impl FmRatio {
    pub fn value(self) -> f32 {
        match self {
            Self::Half => 0.5,
            Self::One => 1.0,
            Self::Two => 2.0,
            Self::Three => 3.0,
            Self::Four => 4.0,
            Self::Five => 5.0,
            Self::Six => 6.0,
            Self::Eight => 8.0,
        }
    }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct FmConfig {
    pub ratio: FmRatio,
    #[serde(rename = "ratioFineCents")]
    pub ratio_fine_cents: i16,
    pub index: u8,
    #[serde(rename = "velocityToIndexPct")]
    pub velocity_to_index_pct: u8,
    #[serde(rename = "modShapePct")]
    pub mod_shape_pct: u8,
    #[serde(rename = "modMixPct")]
    pub mod_mix_pct: u8,
    #[serde(rename = "indexEnv")]
    pub index_env: EnvConfig,
    pub amp: AmpConfig,
    #[serde(rename = "ampEnv")]
    pub amp_env: EnvConfig,
    pub filter: FilterConfig,
    #[serde(rename = "filterEnv")]
    pub filter_env: EnvConfig,
}

impl Default for FmConfig {
    fn default() -> Self {
        let synth = default_synth_config();
        Self {
            ratio: FmRatio::Two,
            ratio_fine_cents: 0,
            index: 50,
            velocity_to_index_pct: 0,
            mod_shape_pct: 0,
            mod_mix_pct: 0,
            index_env: EnvConfig {
                attack_ms: 0.0,
                decay_ms: 250.0,
                sustain_pct: 20.0,
                release_ms: 120.0,
            },
            amp: synth.amp,
            amp_env: EnvConfig {
                attack_ms: 5.0,
                decay_ms: 300.0,
                sustain_pct: 70.0,
                release_ms: 350.0,
            },
            filter: synth.filter,
            filter_env: synth.filter_env,
        }
    }
}

impl FmConfig {
    pub fn common_voice_config(self) -> SynthConfig {
        SynthConfig {
            amp: self.amp,
            amp_env: self.amp_env,
            filter: self.filter,
            filter_env: self.filter_env,
            ..default_synth_config()
        }
    }
}

pub use super::drum_config::{DrumAssignment, DrumConfig, DrumSound, DrumVoiceConfig};
pub use super::pluck_config::PluckConfig;

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct AmpConfig {
    #[serde(rename = "gainPct")]
    pub gain_pct: f32,
    #[serde(rename = "velocitySensitivityPct")]
    pub velocity_sensitivity_pct: f32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct InstrumentSlotConfig {
    #[serde(rename = "type")]
    pub kind: String,
    pub synth: SynthConfig,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fm: Option<FmConfig>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pluck: Option<PluckConfig>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub drum: Option<DrumConfig>,
    #[serde(default)]
    pub mixer: Option<InstrumentMixerConfig>,
    #[serde(default)]
    pub vibrato: super::vibrato::VibratoConfig,
    #[serde(flatten)]
    pub voicing: super::voicing_config::VoicingConfig,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct InstrumentMixerConfig {
    pub route: MixerRoute,
    #[serde(rename = "pan")]
    pub pan_pos: usize,
    #[serde(default = "default_mixer_volume")]
    pub volume: f32,
}

fn default_mixer_volume() -> f32 {
    100.0
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(untagged)]
pub enum FxBusSlotConfig {
    Kind(String),
    Config {
        #[serde(rename = "type", default = "default_fx_bus_slot_type")]
        kind: String,
        #[serde(default)]
        params: std::collections::BTreeMap<String, serde_json::Value>,
    },
}

fn default_fx_bus_slot_type() -> String {
    "none".to_string()
}

impl FxBusSlotConfig {
    pub(super) fn kind_str(&self) -> &str {
        match self {
            FxBusSlotConfig::Kind(s) => s.as_str(),
            FxBusSlotConfig::Config { kind, .. } => kind.as_str(),
        }
    }

    pub(super) fn params(&self) -> Option<&std::collections::BTreeMap<String, serde_json::Value>> {
        match self {
            FxBusSlotConfig::Kind(_) => None,
            FxBusSlotConfig::Config { params, .. } => Some(params),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct FxBusConfig {
    #[serde(default)]
    pub slots: Vec<FxBusSlotConfig>,
    #[serde(rename = "pan")]
    pub pan_pos: usize,
    #[serde(default = "default_fx_bus_volume", rename = "volumePct")]
    pub volume_pct: f32,
}

fn default_fx_bus_volume() -> f32 {
    100.0
}

impl Default for FxBusConfig {
    fn default() -> Self {
        Self {
            slots: Vec::new(),
            pan_pos: 16,
            volume_pct: default_fx_bus_volume(),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct MasterFxConfig {
    #[serde(default)]
    pub slots: Vec<FxBusSlotConfig>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct MixerConfig {
    #[serde(default)]
    pub buses: Vec<FxBusConfig>,
    #[serde(default)]
    pub master: Option<MasterFxConfig>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct InstrumentsConfig {
    pub instruments: Vec<InstrumentSlotConfig>,
    #[serde(default)]
    pub mixer: Option<MixerConfig>,
    #[serde(default = "default_pan_positions", rename = "panPositions")]
    pub pan_positions: usize,
    #[serde(default = "default_master_volume", rename = "masterVolume")]
    pub master_volume: f32,
}

fn default_pan_positions() -> usize {
    DEFAULT_PAN_POSITIONS
}

fn default_master_volume() -> f32 {
    100.0
}

pub fn default_synth_config() -> SynthConfig {
    SynthConfig {
        osc1: OscConfig {
            waveform: WaveformId::Saw,
            level_pct: 80.0,
            octave: 0,
            detune_cents: 0.0,
            pulse_width_pct: 50.0,
        },
        osc2: OscConfig {
            waveform: WaveformId::Square,
            level_pct: 80.0,
            octave: 0,
            detune_cents: 0.0,
            pulse_width_pct: 50.0,
        },
        amp: AmpConfig {
            gain_pct: 80.0,
            velocity_sensitivity_pct: 100.0,
        },
        amp_env: EnvConfig {
            attack_ms: 5.0,
            decay_ms: 120.0,
            sustain_pct: 70.0,
            release_ms: 180.0,
        },
        filter: FilterConfig {
            kind: FilterType::Lowpass,
            cutoff_hz: 8000.0,
            resonance: 0.0,
            env_amount_pct: 0.0,
            key_tracking_pct: 0.0,
        },
        filter_env: EnvConfig {
            attack_ms: 5.0,
            decay_ms: 120.0,
            sustain_pct: 70.0,
            release_ms: 180.0,
        },
    }
}
