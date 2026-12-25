//! The range every FX kind keeps each of its params in, and the default a param it leaves out
//! takes.

use super::fx::{ClockRows, DELAY_MAX_MS};
use super::fx_param::FxParamId;
use super::fx_params::FxKind;

/// `(min, max, default)` in config units; percent params are 0..=100.
pub(super) const fn fx_param_range(kind: FxKind, id: FxParamId) -> Option<(f32, f32, f32)> {
    use FxKind as K;
    use FxParamId as P;
    Some(match (kind, id) {
        (K::Tremolo, P::RateHz) => (0.05, 40.0, 4.0),
        (K::Tremolo, P::DepthPct) => (0.0, 100.0, 60.0),
        (K::Tremolo, P::RatePulses) => (2.0, 768.0, 12.0),
        (K::Vibrato | K::Wah, P::RatePulses) => (2.0, 768.0, 24.0),
        (K::Chorus | K::FilterLfo, P::RatePulses) => (2.0, 768.0, 96.0),
        (K::Flanger, P::RatePulses) => (2.0, 768.0, 192.0),
        (K::AutoPan, P::RatePulses) => (2.0, 768.0, 48.0),
        (kind, id) if ClockRows::of(kind).is_mode(id) => (0.0, 1.0, 0.0),
        (kind, P::PhaseLock) if ClockRows::of(kind).is_rate() => (0.0, 1.0, 1.0),
        (kind, P::PhaseDeg) if ClockRows::of(kind).is_rate() => (0.0, 360.0, 270.0),
        (K::Glitch, P::SlicePulses) => (2.0, 24.0, 6.0),
        (K::Duck | K::Gate | K::FilterFollow, P::ReleasePulses) => (2.0, 96.0, 12.0),
        (K::Delay, P::Feedback) => (0.0, 0.98, 0.35),
        (K::Delay, P::MixPct) => (0.0, 100.0, 35.0),
        (K::Delay, P::SpreadPct) => (0.0, 100.0, 0.0),
        (K::Delay, P::TimeMs) => (1.0, DELAY_MAX_MS, 250.0),
        (K::Delay, P::TimePulses) => (2.0, 96.0, 12.0),
        (K::Vibrato | K::Chorus | K::Flanger, P::RateHz) => (0.02, 20.0, 0.8),
        (K::Vibrato | K::Chorus, P::Feedback) => (-0.95, 0.95, 0.0),
        (K::Flanger, P::Feedback) => (-0.95, 0.95, 0.35),
        (K::Vibrato, P::MixPct) => (0.0, 100.0, 100.0),
        (K::Chorus | K::Flanger, P::MixPct) => (0.0, 100.0, 45.0),
        (K::FilterLfo, P::RateHz) => (0.02, 20.0, 0.5),
        (K::Wah, P::RateHz) => (0.02, 20.0, 1.2),
        (K::FilterLfo | K::Wah, P::DepthPct) => (0.0, 100.0, 70.0),
        (K::FilterLfo, P::CenterHz) => (40.0, 12_000.0, 1600.0),
        (K::Wah, P::CenterHz) => (40.0, 12_000.0, 900.0),
        (K::FilterLfo, P::Q) => (0.25, 20.0, 1.0),
        (K::Wah, P::Q) => (0.25, 20.0, 6.0),
        (K::Reverb, P::MixPct) => (0.0, 100.0, 30.0),
        (K::Reverb, P::Decay) => (0.0, 0.995, 0.72),
        (K::Reverb, P::Damp) => (0.0, 0.98, 0.35),
        (K::Glitch, P::ChancePct) => (0.0, 100.0, 8.0),
        (K::Glitch, P::SliceMs) => (5.0, 500.0, 80.0),
        (K::AutoPan, P::RateHz) => (0.02, 20.0, 0.5),
        (K::AutoPan, P::DepthPct) => (0.0, 100.0, 100.0),
        (K::Duck, P::Threshold) => (0.0, 1.0, 0.3),
        (K::Duck, P::AmountPct) => (0.0, 100.0, 70.0),
        (K::Duck, P::AttackMs) => (1.0, 500.0, 8.0),
        (K::Duck, P::ReleaseMs) => (1.0, 5000.0, 100.0),
        (K::Gate, P::Threshold) => (0.0, 1.0, 0.1),
        (K::Gate, P::AmountPct) => (0.0, 100.0, 100.0),
        (K::Gate, P::AttackMs) => (1.0, 500.0, 2.0),
        (K::Gate, P::ReleaseMs) => (1.0, 5000.0, 100.0),
        (K::FilterFollow, P::CenterHz) => (40.0, 12_000.0, 500.0),
        (K::FilterFollow, P::AmountPct) => (-100.0, 100.0, 70.0),
        (K::FilterFollow, P::Q) => (0.25, 20.0, 2.0),
        (K::FilterFollow, P::AttackMs) => (1.0, 500.0, 5.0),
        (K::FilterFollow, P::ReleaseMs) => (1.0, 5000.0, 100.0),
        (K::Vocoder, P::MixPct) => (0.0, 100.0, 100.0),
        (K::Vocoder, P::ShiftSemis) => (-12.0, 12.0, 0.0),
        (K::Vocoder, P::NoisePct) => (0.0, 100.0, 30.0),
        (K::Vocoder, P::AttackMs) => (1.0, 100.0, 5.0),
        (K::Vocoder, P::ReleaseMs) => (1.0, 5000.0, 40.0),
        (K::Saturator, P::Drive) => (0.0, 20.0, 1.8),
        (K::Distortion, P::Drive) => (0.0, 50.0, 2.5),
        (K::Distortion, P::Clip) => (0.05, 1.0, 0.6),
        (K::Bitcrusher, P::RateDiv) => (1.0, 128.0, 4.0),
        (K::Bitcrusher, P::Bits) => (1.0, 16.0, 6.0),
        (K::Compressor, P::ThresholdDb) => (-60.0, 0.0, -24.0),
        (K::Compressor, P::Ratio) => (1.0, 20.0, 4.0),
        (K::Compressor, P::AttackMs) => (1.0, 200.0, 10.0),
        (K::Compressor, P::ReleaseMs) => (5.0, 2000.0, 100.0),
        (K::Compressor, P::MakeupDb) => (0.0, 18.0, 0.0),
        (K::Eq, P::LowGainDb | P::MidGainDb | P::HighGainDb) => (-12.0, 12.0, 0.0),
        (K::Eq, P::MidFreqHz) => (40.0, 8000.0, 1000.0),
        (K::Eq, P::MidQ) => (0.25, 20.0, 1.0),
        (K::Vinyl, P::SaturationPct) => (0.0, 100.0, 15.0),
        (K::Vinyl, P::CracklePct) => (0.0, 100.0, 8.0),
        (K::Vinyl, P::WarpDepthPct) => (0.0, 100.0, 5.0),
        (
            K::Glitch
            | K::Saturator
            | K::Distortion
            | K::Bitcrusher
            | K::Compressor
            | K::Eq
            | K::Vinyl,
            P::MixPct,
        ) => (0.0, 100.0, 100.0),
        _ => return None,
    })
}

/// Clamps a config-unit value into its range; percent params come back as 0..=1.
pub(super) fn clamp_fx_param(id: FxParamId, (min, max, _): (f32, f32, f32), value: f32) -> f32 {
    let value = value.clamp(min, max);
    if id.is_percent() {
        value / 100.0
    } else {
        value
    }
}
