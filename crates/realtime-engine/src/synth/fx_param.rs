use super::fx_param_ranges::{clamp_fx_param, fx_param_range};
use super::fx_params::{ClockSync, FilterLfoKind, FxBusParams, FxKind, ModDelayKind};
use serde::{Deserialize, Serialize};

pub use super::scalar_param::ScalarMutation as FxParamMutation;

/// A new id goes after the last one, here and at the end of `ALL`.
#[derive(Clone, Copy, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum FxParamId {
    RateHz,
    DepthPct,
    Feedback,
    MixPct,
    SpreadPct,
    CenterHz,
    Q,
    Decay,
    Damp,
    ChancePct,
    SliceMs,
    Threshold,
    AmountPct,
    AttackMs,
    ReleaseMs,
    Drive,
    Clip,
    Bits,
    RateDiv,
    ThresholdDb,
    Ratio,
    MakeupDb,
    LowGainDb,
    MidGainDb,
    MidFreqHz,
    MidQ,
    HighGainDb,
    SaturationPct,
    CracklePct,
    WarpDepthPct,
    TimeMs,
    TimeMode,
    TimePulses,
    RateMode,
    RatePulses,
    PhaseLock,
    SliceMode,
    SlicePulses,
    ReleaseMode,
    ReleasePulses,
    PhaseDeg,
}

impl FxParamId {
    pub const ALL: [Self; 41] = [
        Self::RateHz,
        Self::DepthPct,
        Self::Feedback,
        Self::MixPct,
        Self::SpreadPct,
        Self::CenterHz,
        Self::Q,
        Self::Decay,
        Self::Damp,
        Self::ChancePct,
        Self::SliceMs,
        Self::Threshold,
        Self::AmountPct,
        Self::AttackMs,
        Self::ReleaseMs,
        Self::Drive,
        Self::Clip,
        Self::Bits,
        Self::RateDiv,
        Self::ThresholdDb,
        Self::Ratio,
        Self::MakeupDb,
        Self::LowGainDb,
        Self::MidGainDb,
        Self::MidFreqHz,
        Self::MidQ,
        Self::HighGainDb,
        Self::SaturationPct,
        Self::CracklePct,
        Self::WarpDepthPct,
        Self::TimeMs,
        Self::TimeMode,
        Self::TimePulses,
        Self::RateMode,
        Self::RatePulses,
        Self::PhaseLock,
        Self::SliceMode,
        Self::SlicePulses,
        Self::ReleaseMode,
        Self::ReleasePulses,
        Self::PhaseDeg,
    ];

    pub(super) const fn is_percent(self) -> bool {
        matches!(
            self,
            Self::DepthPct
                | Self::MixPct
                | Self::SpreadPct
                | Self::ChancePct
                | Self::AmountPct
                | Self::SaturationPct
                | Self::CracklePct
                | Self::WarpDepthPct
        )
    }
}

/// `ALL` lists every id at its discriminant, so a latest-value cell indexes by `id as usize`.
/// A new id goes last, both in the enum and in `ALL`, so one left out of `ALL` fails here.
const _: () = {
    assert!(FxParamId::PhaseDeg as usize + 1 == FxParamId::ALL.len());
    let mut index = 0;
    while index < FxParamId::ALL.len() {
        assert!(FxParamId::ALL[index] as usize == index);
        index += 1;
    }
};

pub(super) const fn ranged_fx_kind(params: &FxBusParams) -> FxKind {
    match params {
        FxBusParams::None => FxKind::None,
        FxBusParams::Tremolo { .. } => FxKind::Tremolo,
        FxBusParams::Delay { .. } => FxKind::Delay,
        FxBusParams::ModDelay {
            kind: ModDelayKind::Vibrato,
            ..
        } => FxKind::Vibrato,
        FxBusParams::ModDelay {
            kind: ModDelayKind::Chorus,
            ..
        } => FxKind::Chorus,
        FxBusParams::ModDelay {
            kind: ModDelayKind::Flanger,
            ..
        } => FxKind::Flanger,
        FxBusParams::FilterLfo {
            kind: FilterLfoKind::FilterLfo,
            ..
        } => FxKind::FilterLfo,
        FxBusParams::FilterLfo {
            kind: FilterLfoKind::Wah,
            ..
        } => FxKind::Wah,
        FxBusParams::Reverb { .. } => FxKind::Reverb,
        FxBusParams::Glitch { .. } => FxKind::Glitch,
        FxBusParams::AutoPan { .. } => FxKind::AutoPan,
        FxBusParams::Duck { .. } => FxKind::Duck,
        FxBusParams::Saturator { .. } => FxKind::Saturator,
        FxBusParams::Distortion { .. } => FxKind::Distortion,
        FxBusParams::Bitcrusher { .. } => FxKind::Bitcrusher,
        FxBusParams::Compressor { .. } => FxKind::Compressor,
        FxBusParams::Eq { .. } => FxKind::Eq,
        FxBusParams::Vinyl { .. } => FxKind::Vinyl,
    }
}

pub(super) fn apply_fx_param(
    params: &mut FxBusParams,
    id: FxParamId,
    value: f32,
) -> FxParamMutation {
    if !value.is_finite() {
        return FxParamMutation::Rejected;
    }
    let Some(range) = fx_param_range(ranged_fx_kind(params), id) else {
        return FxParamMutation::Rejected;
    };
    let value = clamp_fx_param(id, range, value);
    match params {
        FxBusParams::None => FxParamMutation::Rejected,
        FxBusParams::Tremolo {
            rate_hz,
            rate_sync,
            depth,
        } => match id {
            FxParamId::RateHz => set_f32(rate_hz, value),
            FxParamId::DepthPct => set_f32(depth, value),
            _ => set_clock_sync(rate_sync, id, value),
        },
        FxBusParams::Delay {
            time_ms,
            time_sync,
            feedback,
            mix,
            spread,
        } => match id {
            FxParamId::TimeMs => set_f32(time_ms, value),
            FxParamId::Feedback => set_f32(feedback, value),
            FxParamId::MixPct => set_f32(mix, value),
            FxParamId::SpreadPct => set_f32(spread, value),
            _ => set_clock_sync(time_sync, id, value),
        },
        FxBusParams::ModDelay {
            rate_hz,
            rate_sync,
            feedback,
            mix,
            ..
        } => match id {
            FxParamId::RateHz => set_f32(rate_hz, value),
            FxParamId::Feedback => set_f32(feedback, value),
            FxParamId::MixPct => set_f32(mix, value),
            _ => set_clock_sync(rate_sync, id, value),
        },
        FxBusParams::FilterLfo {
            rate_hz,
            rate_sync,
            depth,
            center_hz,
            q,
            ..
        } => match id {
            FxParamId::RateHz => set_f32(rate_hz, value),
            FxParamId::CenterHz => set_f32(center_hz, value),
            FxParamId::DepthPct => set_f32(depth, value),
            FxParamId::Q => set_f32(q, value),
            _ => set_clock_sync(rate_sync, id, value),
        },
        FxBusParams::Reverb { mix, decay, damp } => match id {
            FxParamId::Decay => set_f32(decay, value),
            FxParamId::Damp => set_f32(damp, value),
            FxParamId::MixPct => set_f32(mix, value),
            _ => FxParamMutation::Rejected,
        },
        FxBusParams::Glitch {
            chance,
            slice_ms,
            slice_sync,
            mix,
        } => match id {
            FxParamId::ChancePct => set_f32(chance, value),
            FxParamId::SliceMs => set_f32(slice_ms, value),
            FxParamId::MixPct => set_f32(mix, value),
            _ => set_clock_sync(slice_sync, id, value),
        },
        FxBusParams::AutoPan {
            rate_hz,
            rate_sync,
            depth,
        } => match id {
            FxParamId::RateHz => set_f32(rate_hz, value),
            FxParamId::DepthPct => set_f32(depth, value),
            _ => set_clock_sync(rate_sync, id, value),
        },
        FxBusParams::Duck {
            threshold,
            amount,
            attack_ms,
            release_ms,
            release_sync,
            ..
        } => match id {
            FxParamId::Threshold => set_f32(threshold, value),
            FxParamId::AmountPct => set_f32(amount, value),
            FxParamId::AttackMs => set_f32(attack_ms, value),
            FxParamId::ReleaseMs => set_f32(release_ms, value),
            _ => set_clock_sync(release_sync, id, value),
        },
        FxBusParams::Saturator { drive, mix } => match id {
            FxParamId::Drive => set_f32(drive, value),
            FxParamId::MixPct => set_f32(mix, value),
            _ => FxParamMutation::Rejected,
        },
        FxBusParams::Distortion { drive, clip, mix } => match id {
            FxParamId::Drive => set_f32(drive, value),
            FxParamId::Clip => set_f32(clip, value),
            FxParamId::MixPct => set_f32(mix, value),
            _ => FxParamMutation::Rejected,
        },
        FxBusParams::Bitcrusher {
            rate_div,
            bits,
            mix,
        } => match id {
            FxParamId::Bits => set_u32(bits, value.round() as u32),
            FxParamId::RateDiv => set_u32(rate_div, value.round() as u32),
            FxParamId::MixPct => set_f32(mix, value),
            _ => FxParamMutation::Rejected,
        },
        FxBusParams::Compressor {
            threshold_db,
            ratio,
            attack_ms,
            release_ms,
            makeup_db,
            mix,
        } => match id {
            FxParamId::ThresholdDb => set_f32(threshold_db, value),
            FxParamId::Ratio => set_f32(ratio, value),
            FxParamId::AttackMs => set_f32(attack_ms, value),
            FxParamId::ReleaseMs => set_f32(release_ms, value),
            FxParamId::MakeupDb => set_f32(makeup_db, value),
            FxParamId::MixPct => set_f32(mix, value),
            _ => FxParamMutation::Rejected,
        },
        FxBusParams::Eq {
            low_gain_db,
            mid_gain_db,
            mid_freq_hz,
            mid_q,
            high_gain_db,
            mix,
        } => match id {
            FxParamId::LowGainDb => set_f32(low_gain_db, value),
            FxParamId::MidGainDb => set_f32(mid_gain_db, value),
            FxParamId::MidFreqHz => set_f32(mid_freq_hz, value),
            FxParamId::MidQ => set_f32(mid_q, value),
            FxParamId::HighGainDb => set_f32(high_gain_db, value),
            FxParamId::MixPct => set_f32(mix, value),
            _ => FxParamMutation::Rejected,
        },
        FxBusParams::Vinyl {
            saturation,
            crackle,
            warp_depth,
            mix,
        } => match id {
            FxParamId::SaturationPct => set_f32(saturation, value),
            FxParamId::CracklePct => set_f32(crackle, value),
            FxParamId::WarpDepthPct => set_f32(warp_depth, value),
            FxParamId::MixPct => set_f32(mix, value),
            _ => FxParamMutation::Rejected,
        },
    }
}

/// A Mode row, its note's pulses or an LFO's Phase Lock or Phase; the range check before it
/// already rejected an id the slot's type has no row for.
fn set_clock_sync(sync: &mut ClockSync, id: FxParamId, value: f32) -> FxParamMutation {
    match id {
        FxParamId::RateMode
        | FxParamId::TimeMode
        | FxParamId::SliceMode
        | FxParamId::ReleaseMode => {
            let mode = u8::from(value >= 0.5);
            changed(std::mem::replace(&mut sync.mode, mode) != mode)
        }
        FxParamId::RatePulses
        | FxParamId::TimePulses
        | FxParamId::SlicePulses
        | FxParamId::ReleasePulses => set_f32(&mut sync.pulses, value.round()),
        FxParamId::PhaseLock => {
            let lock = value >= 0.5;
            changed(std::mem::replace(&mut sync.lock, lock) != lock)
        }
        FxParamId::PhaseDeg => set_f32(&mut sync.phase_deg, value),
        _ => FxParamMutation::Rejected,
    }
}

fn changed(changed: bool) -> FxParamMutation {
    if changed {
        FxParamMutation::Changed
    } else {
        FxParamMutation::Unchanged
    }
}

fn set_f32(current: &mut f32, next: f32) -> FxParamMutation {
    if current.to_bits() == next.to_bits() {
        FxParamMutation::Unchanged
    } else {
        *current = next;
        FxParamMutation::Changed
    }
}

fn set_u32(current: &mut u32, next: u32) -> FxParamMutation {
    if *current == next {
        FxParamMutation::Unchanged
    } else {
        *current = next;
        FxParamMutation::Changed
    }
}
