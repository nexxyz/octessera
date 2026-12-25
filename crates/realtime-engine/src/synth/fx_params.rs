pub(super) use super::fx_kind::FxKind;
use super::fx_param::FxParamId;
use super::fx_param_ranges::{clamp_fx_param, fx_param_range};
use super::types::FxBusSlotConfig;
use serde::de::IntoDeserializer;
use serde::Deserialize;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum ModDelayKind {
    Vibrato,
    Chorus,
    Flanger,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum FilterLfoKind {
    FilterLfo,
    Wah,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum FxSource {
    Instrument(usize),
    Bus(usize),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum FxSourceTap {
    Pre,
    Post,
}

/// A rate or time a Mode row can put on the tempo clock: `mode` 0 plays the fixed Hz or ms, 1 a
/// cycle or length `pulses` clock pulses long. A locked rate also takes its phase from the clock;
/// only the LFO rates have a Phase Lock row, so a Delay's Time, a Slice and a Release are never
/// locked.
/// `phase_deg` is a locked LFO's Phase, where in its sine it sits on the beat.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct ClockSync {
    pub(super) mode: u8,
    pub(super) pulses: f32,
    pub(super) lock: bool,
    pub(super) phase_deg: f32,
}

impl ClockSync {
    /// The fixed Hz or ms value plays.
    #[cfg(test)]
    pub(super) const FIXED: Self = Self {
        mode: 0,
        pulses: 24.0,
        lock: true,
        phase_deg: 270.0,
    };

    /// Whether the clock times the value.
    pub(super) fn is_note(&self) -> bool {
        self.mode == 1
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum FxBusParams {
    None,
    Tremolo {
        rate_hz: f32,
        rate_sync: ClockSync,
        depth: f32,
    },
    Delay {
        time_ms: f32,
        time_sync: ClockSync,
        feedback: f32,
        mix: f32,
        spread: f32,
    },
    ModDelay {
        kind: ModDelayKind,
        rate_hz: f32,
        rate_sync: ClockSync,
        depth_ms: f32,
        base_ms: f32,
        feedback: f32,
        mix: f32,
    },
    FilterLfo {
        kind: FilterLfoKind,
        rate_hz: f32,
        rate_sync: ClockSync,
        depth: f32,
        center_hz: f32,
        q: f32,
    },
    Reverb {
        mix: f32,
        decay: f32,
        damp: f32,
    },
    Glitch {
        chance: f32,
        slice_ms: f32,
        slice_sync: ClockSync,
        mix: f32,
    },
    AutoPan {
        rate_hz: f32,
        rate_sync: ClockSync,
        depth: f32,
    },
    Duck {
        source: FxSource,
        source_tap: FxSourceTap,
        threshold: f32,
        amount: f32,
        attack_ms: f32,
        release_ms: f32,
        release_sync: ClockSync,
    },
    Gate {
        source: FxSource,
        source_tap: FxSourceTap,
        threshold: f32,
        amount: f32,
        attack_ms: f32,
        release_ms: f32,
        release_sync: ClockSync,
    },
    FilterFollow {
        source: FxSource,
        source_tap: FxSourceTap,
        center_hz: f32,
        amount: f32,
        q: f32,
        attack_ms: f32,
        release_ms: f32,
        release_sync: ClockSync,
    },
    Vocoder {
        source: FxSource,
        source_tap: FxSourceTap,
        mix: f32,
        shift_semis: f32,
        noise: f32,
        attack_ms: f32,
        release_ms: f32,
    },
    Saturator {
        drive: f32,
        mix: f32,
    },
    Distortion {
        drive: f32,
        clip: f32,
        mix: f32,
    },
    Bitcrusher {
        rate_div: u32,
        bits: u32,
        mix: f32,
    },
    Compressor {
        threshold_db: f32,
        ratio: f32,
        attack_ms: f32,
        release_ms: f32,
        makeup_db: f32,
        mix: f32,
    },
    Eq {
        low_gain_db: f32,
        mid_gain_db: f32,
        mid_freq_hz: f32,
        mid_q: f32,
        high_gain_db: f32,
        mix: f32,
    },
    Vinyl {
        saturation: f32,
        crackle: f32,
        warp_depth: f32,
        mix: f32,
    },
}

impl FxBusParams {
    /// The Source and Source Tap of an FX that listens to one; the one place that says which do.
    pub(super) fn source(&self) -> Option<(FxSource, FxSourceTap)> {
        match *self {
            Self::Duck {
                source, source_tap, ..
            }
            | Self::Gate {
                source, source_tap, ..
            }
            | Self::FilterFollow {
                source, source_tap, ..
            }
            | Self::Vocoder {
                source, source_tap, ..
            } => Some((source, source_tap)),
            _ => None,
        }
    }
}

pub(super) fn compile_fx_bus_params(cfg: &FxBusSlotConfig) -> FxBusParams {
    let kind = FxKind::parse(cfg.kind_str()).unwrap_or(FxKind::None);
    let ranged = |key: &str, id: FxParamId| ranged_param(cfg, kind, key, id);
    match kind {
        FxKind::None => FxBusParams::None,
        FxKind::Tremolo => FxBusParams::Tremolo {
            rate_hz: ranged("rateHz", FxParamId::RateHz),
            rate_sync: rate_sync(&ranged),
            depth: ranged("depthPct", FxParamId::DepthPct),
        },
        FxKind::Delay => FxBusParams::Delay {
            time_ms: ranged("timeMs", FxParamId::TimeMs),
            time_sync: time_sync(
                &ranged,
                ("timeMode", FxParamId::TimeMode),
                ("timePulses", FxParamId::TimePulses),
            ),
            feedback: ranged("feedback", FxParamId::Feedback),
            mix: ranged("mixPct", FxParamId::MixPct),
            spread: ranged("spreadPct", FxParamId::SpreadPct),
        },
        FxKind::Vibrato => mod_delay(cfg, ranged, ModDelayKind::Vibrato),
        FxKind::Chorus => mod_delay(cfg, ranged, ModDelayKind::Chorus),
        FxKind::Flanger => mod_delay(cfg, ranged, ModDelayKind::Flanger),
        FxKind::FilterLfo => filter_lfo(&ranged, FilterLfoKind::FilterLfo),
        FxKind::Wah => filter_lfo(&ranged, FilterLfoKind::Wah),
        FxKind::Reverb => FxBusParams::Reverb {
            mix: ranged("mixPct", FxParamId::MixPct),
            decay: ranged("decay", FxParamId::Decay),
            damp: ranged("damp", FxParamId::Damp),
        },
        FxKind::Glitch => FxBusParams::Glitch {
            chance: ranged("chancePct", FxParamId::ChancePct),
            slice_ms: ranged("sliceMs", FxParamId::SliceMs),
            slice_sync: time_sync(
                &ranged,
                ("sliceMode", FxParamId::SliceMode),
                ("slicePulses", FxParamId::SlicePulses),
            ),
            mix: ranged("mixPct", FxParamId::MixPct),
        },
        FxKind::AutoPan => FxBusParams::AutoPan {
            rate_hz: ranged("rateHz", FxParamId::RateHz),
            rate_sync: rate_sync(&ranged),
            depth: ranged("depthPct", FxParamId::DepthPct),
        },
        FxKind::Duck => FxBusParams::Duck {
            source: fx_source_from_config(cfg),
            source_tap: fx_source_tap_from_config(cfg),
            threshold: ranged("threshold", FxParamId::Threshold),
            amount: ranged("amountPct", FxParamId::AmountPct),
            attack_ms: ranged("attackMs", FxParamId::AttackMs),
            release_ms: ranged("releaseMs", FxParamId::ReleaseMs),
            release_sync: time_sync(
                &ranged,
                ("releaseMode", FxParamId::ReleaseMode),
                ("releasePulses", FxParamId::ReleasePulses),
            ),
        },
        FxKind::Gate => FxBusParams::Gate {
            source: fx_source_from_config(cfg),
            source_tap: fx_source_tap_from_config(cfg),
            threshold: ranged("threshold", FxParamId::Threshold),
            amount: ranged("amountPct", FxParamId::AmountPct),
            attack_ms: ranged("attackMs", FxParamId::AttackMs),
            release_ms: ranged("releaseMs", FxParamId::ReleaseMs),
            release_sync: time_sync(
                &ranged,
                ("releaseMode", FxParamId::ReleaseMode),
                ("releasePulses", FxParamId::ReleasePulses),
            ),
        },
        FxKind::FilterFollow => FxBusParams::FilterFollow {
            source: fx_source_from_config(cfg),
            source_tap: fx_source_tap_from_config(cfg),
            center_hz: ranged("centerHz", FxParamId::CenterHz),
            amount: ranged("amountPct", FxParamId::AmountPct),
            q: ranged("q", FxParamId::Q),
            attack_ms: ranged("attackMs", FxParamId::AttackMs),
            release_ms: ranged("releaseMs", FxParamId::ReleaseMs),
            release_sync: time_sync(
                &ranged,
                ("releaseMode", FxParamId::ReleaseMode),
                ("releasePulses", FxParamId::ReleasePulses),
            ),
        },
        FxKind::Vocoder => FxBusParams::Vocoder {
            source: fx_source_from_config(cfg),
            source_tap: fx_source_tap_from_config(cfg),
            mix: ranged("mixPct", FxParamId::MixPct),
            shift_semis: ranged("shiftSemis", FxParamId::ShiftSemis),
            noise: ranged("noisePct", FxParamId::NoisePct),
            attack_ms: ranged("attackMs", FxParamId::AttackMs),
            release_ms: ranged("releaseMs", FxParamId::ReleaseMs),
        },
        FxKind::Saturator => FxBusParams::Saturator {
            drive: ranged("drive", FxParamId::Drive),
            mix: ranged("mixPct", FxParamId::MixPct),
        },
        FxKind::Distortion => FxBusParams::Distortion {
            drive: ranged("drive", FxParamId::Drive),
            clip: ranged("clip", FxParamId::Clip),
            mix: ranged("mixPct", FxParamId::MixPct),
        },
        FxKind::Bitcrusher => FxBusParams::Bitcrusher {
            rate_div: ranged("rateDiv", FxParamId::RateDiv).round() as u32,
            bits: ranged("bits", FxParamId::Bits).round() as u32,
            mix: ranged("mixPct", FxParamId::MixPct),
        },
        FxKind::Compressor => FxBusParams::Compressor {
            threshold_db: ranged("thresholdDb", FxParamId::ThresholdDb),
            ratio: ranged("ratio", FxParamId::Ratio),
            attack_ms: ranged("attackMs", FxParamId::AttackMs),
            release_ms: ranged("releaseMs", FxParamId::ReleaseMs),
            makeup_db: ranged("makeupDb", FxParamId::MakeupDb),
            mix: ranged("mixPct", FxParamId::MixPct),
        },
        FxKind::Eq => FxBusParams::Eq {
            low_gain_db: ranged("lowGainDb", FxParamId::LowGainDb),
            mid_gain_db: ranged("midGainDb", FxParamId::MidGainDb),
            mid_freq_hz: ranged("midFreqHz", FxParamId::MidFreqHz),
            mid_q: ranged("midQ", FxParamId::MidQ),
            high_gain_db: ranged("highGainDb", FxParamId::HighGainDb),
            mix: ranged("mixPct", FxParamId::MixPct),
        },
        FxKind::Vinyl => FxBusParams::Vinyl {
            saturation: ranged("saturationPct", FxParamId::SaturationPct),
            crackle: ranged("cracklePct", FxParamId::CracklePct),
            warp_depth: ranged("warpDepthPct", FxParamId::WarpDepthPct),
            mix: ranged("mixPct", FxParamId::MixPct),
        },
    }
}

fn mod_delay(
    cfg: &FxBusSlotConfig,
    ranged: impl Fn(&str, FxParamId) -> f32,
    kind: ModDelayKind,
) -> FxBusParams {
    let fx_kind = match kind {
        ModDelayKind::Vibrato => FxKind::Vibrato,
        ModDelayKind::Chorus => FxKind::Chorus,
        ModDelayKind::Flanger => FxKind::Flanger,
    };
    let base_ms = compiled_param(cfg, fx_kind, "baseMs");
    FxBusParams::ModDelay {
        kind,
        rate_hz: ranged("rateHz", FxParamId::RateHz),
        rate_sync: rate_sync(&ranged),
        depth_ms: compiled_param(cfg, fx_kind, "depthMs").min(MOD_DELAY_MAX_MS - base_ms),
        base_ms,
        feedback: ranged("feedback", FxParamId::Feedback),
        mix: ranged("mixPct", FxParamId::MixPct),
    }
}

fn filter_lfo(ranged: &impl Fn(&str, FxParamId) -> f32, kind: FilterLfoKind) -> FxBusParams {
    FxBusParams::FilterLfo {
        kind,
        rate_hz: ranged("rateHz", FxParamId::RateHz),
        rate_sync: rate_sync(ranged),
        depth: ranged("depthPct", FxParamId::DepthPct),
        center_hz: ranged("centerHz", FxParamId::CenterHz),
        q: ranged("q", FxParamId::Q),
    }
}

/// An LFO's Rate Mode, Rate Note pulses, Phase Lock and Phase.
fn rate_sync(ranged: &impl Fn(&str, FxParamId) -> f32) -> ClockSync {
    ClockSync {
        lock: ranged("phaseLock", FxParamId::PhaseLock) >= 0.5,
        phase_deg: ranged("phaseDeg", FxParamId::PhaseDeg),
        ..time_sync(
            ranged,
            ("rateMode", FxParamId::RateMode),
            ("ratePulses", FxParamId::RatePulses),
        )
    }
}

/// A Mode row and its note's pulses.
fn time_sync(
    ranged: &impl Fn(&str, FxParamId) -> f32,
    (mode_key, mode_id): (&str, FxParamId),
    (pulses_key, pulses_id): (&str, FxParamId),
) -> ClockSync {
    ClockSync {
        mode: u8::from(ranged(mode_key, mode_id) >= 0.5),
        pulses: ranged(pulses_key, pulses_id).round(),
        lock: false,
        phase_deg: 270.0,
    }
}

fn ranged_param(cfg: &FxBusSlotConfig, kind: FxKind, key: &str, id: FxParamId) -> f32 {
    let range = fx_param_range(kind, id).expect("every compiled FX param has a range");
    clamp_fx_param(id, range, param_f32(cfg, key, range.2))
}

fn compiled_param(cfg: &FxBusSlotConfig, kind: FxKind, key: &str) -> f32 {
    let (min, max, default) =
        compiled_param_range(kind, key).expect("every compiled FX param has a range");
    param_f32(cfg, key, default).clamp(min, max)
}

/// The longest delay Vibrato, Chorus and Flanger sweep to: Depth stops where Base + Depth
/// reaches it.
pub const MOD_DELAY_MAX_MS: f32 = 100.0;

/// `(min, max, default)` in saved units for one number parameter of an FX type, the table
/// the menu's FX rows agree with; `None` when the type has no such parameter.
pub fn fx_param_saved_range(kind: &str, key: &str) -> Option<(f32, f32, f32)> {
    let kind = FxKind::parse(kind)?;
    compiled_param_range(kind, key).or_else(|| {
        let id: Result<FxParamId, serde::de::value::Error> =
            FxParamId::deserialize(key.into_deserializer());
        fx_param_range(kind, id.ok()?)
    })
}

/// The ranges of the parameters a slot sets when it compiles and never moves live.
fn compiled_param_range(kind: FxKind, key: &str) -> Option<(f32, f32, f32)> {
    Some(match (kind, key) {
        (FxKind::Vibrato, "depthMs") => (0.0, 40.0, 6.0),
        (FxKind::Vibrato, "baseMs") => (0.1, 80.0, 8.0),
        (FxKind::Chorus, "depthMs") => (0.0, 40.0, 14.0),
        (FxKind::Chorus, "baseMs") => (0.1, 80.0, 22.0),
        (FxKind::Flanger, "depthMs") => (0.0, 40.0, 2.0),
        (FxKind::Flanger, "baseMs") => (0.1, 80.0, 3.0),
        _ => return None,
    })
}

pub(super) fn parse_fx_source(source: &str) -> FxSource {
    if let Some(rest) = source.strip_prefix('B') {
        return rest
            .parse::<usize>()
            .ok()
            .and_then(|n| n.checked_sub(1))
            .map(FxSource::Bus)
            .unwrap_or(FxSource::Instrument(0));
    }
    source
        .strip_prefix('I')
        .and_then(|rest| rest.parse::<usize>().ok())
        .and_then(|n| n.checked_sub(1))
        .map(FxSource::Instrument)
        .unwrap_or(FxSource::Instrument(0))
}

fn fx_source_from_config(cfg: &FxBusSlotConfig) -> FxSource {
    let source = cfg
        .params()
        .and_then(|params| params.get("source"))
        .and_then(|value| value.as_str())
        .unwrap_or("I1");
    parse_fx_source(source)
}

fn fx_source_tap_from_config(cfg: &FxBusSlotConfig) -> FxSourceTap {
    match cfg
        .params()
        .and_then(|params| params.get("sourceTap"))
        .and_then(|value| value.as_str())
    {
        Some("post") => FxSourceTap::Post,
        _ => FxSourceTap::Pre,
    }
}

fn param_f32(cfg: &FxBusSlotConfig, key: &str, fallback: f32) -> f32 {
    cfg.params()
        .and_then(|params| params.get(key))
        .and_then(|value| {
            value
                .as_f64()
                .or(value.as_bool().map(|on| f64::from(u8::from(on))))
        })
        .map(|value| value as f32)
        .unwrap_or(fallback)
}
