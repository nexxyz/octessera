use super::super::super::scalar_param::ScalarMutation;
use super::super::momentary_fx_state::MomentaryFxKind;
use super::super::{MomentaryFxParams, PreparedMomentaryFxUpdate};
use super::{
    CrushParams, DubThrowParams, FreezeParams, MomentaryFxVoice, OctaveSweepParams,
    PitchShiftParams, ReverseParams, StutterParams, TapeStopParams, TranceGateParams, WashParams,
};
use serde_json::Value;
use std::collections::BTreeMap;

impl MomentaryFxVoice {
    pub(in crate::synth::engine) fn apply_update(
        &mut self,
        update: PreparedMomentaryFxUpdate,
    ) -> ScalarMutation {
        fn replace<T: PartialEq>(current: &mut T, next: T) -> ScalarMutation {
            if *current == next {
                return ScalarMutation::Unchanged;
            }
            *current = next;
            ScalarMutation::Changed
        }
        match (self, update.params) {
            (Self::Stutter(voice), MomentaryFxParams::Stutter(next)) => {
                if voice.params == next {
                    return ScalarMutation::Unchanged;
                }
                voice.retime(next);
                ScalarMutation::Changed
            }
            (Self::Freeze(voice), MomentaryFxParams::Freeze(next)) => {
                replace(&mut voice.params, next)
            }
            (Self::FilterSweep(voice), MomentaryFxParams::FilterSweep(next)) => {
                voice.sweep.update(next)
            }
            (Self::PitchShift(voice), MomentaryFxParams::PitchShift(next)) => voice.update(next),
            (Self::TapeStop(voice), MomentaryFxParams::TapeStop(next)) => {
                if voice.params == next {
                    return ScalarMutation::Unchanged;
                }
                voice.retime(next);
                ScalarMutation::Changed
            }
            (Self::Reverse(voice), MomentaryFxParams::Reverse(next)) => {
                if voice.params == next {
                    return ScalarMutation::Unchanged;
                }
                voice.retime(next);
                ScalarMutation::Changed
            }
            (Self::TranceGate(voice), MomentaryFxParams::TranceGate(next)) => {
                if voice.params == next {
                    return ScalarMutation::Unchanged;
                }
                voice.retime(next);
                ScalarMutation::Changed
            }
            (Self::DubThrow(voice), MomentaryFxParams::DubThrow(next)) => {
                if voice.params == next {
                    return ScalarMutation::Unchanged;
                }
                voice.retime(next);
                ScalarMutation::Changed
            }
            (Self::Wash(voice), MomentaryFxParams::Wash(next)) => replace(&mut voice.params, next),
            (Self::HpRiser(voice), MomentaryFxParams::HpRiser(next)) => voice.sweep.update(next),
            (Self::Crush(voice), MomentaryFxParams::Crush(next)) => {
                replace(&mut voice.params, next)
            }
            _ => ScalarMutation::Rejected,
        }
    }
}

/// The prepared live update of a Play FX type.
pub(in crate::synth::engine) fn prepare_voice_update(
    kind: MomentaryFxKind,
    epoch: u64,
    params: &BTreeMap<String, Value>,
    sample_rate: u32,
) -> PreparedMomentaryFxUpdate {
    let params = match kind {
        MomentaryFxKind::Stutter => {
            MomentaryFxParams::Stutter(StutterParams::from_map(params, sample_rate))
        }
        MomentaryFxKind::Freeze => {
            MomentaryFxParams::Freeze(FreezeParams::from_map(params, sample_rate))
        }
        MomentaryFxKind::FilterSweep => {
            MomentaryFxParams::FilterSweep(OctaveSweepParams::filter_sweep(params, sample_rate))
        }
        MomentaryFxKind::PitchShift => {
            MomentaryFxParams::PitchShift(PitchShiftParams::from_map(params, sample_rate))
        }
        MomentaryFxKind::TapeStop => {
            MomentaryFxParams::TapeStop(TapeStopParams::from_map(params, sample_rate))
        }
        MomentaryFxKind::Reverse => {
            MomentaryFxParams::Reverse(ReverseParams::from_map(params, sample_rate))
        }
        MomentaryFxKind::TranceGate => {
            MomentaryFxParams::TranceGate(TranceGateParams::from_map(params, sample_rate))
        }
        MomentaryFxKind::DubThrow => {
            MomentaryFxParams::DubThrow(DubThrowParams::from_map(params, sample_rate))
        }
        MomentaryFxKind::Wash => MomentaryFxParams::Wash(WashParams::from_map(params, sample_rate)),
        MomentaryFxKind::HpRiser => {
            MomentaryFxParams::HpRiser(OctaveSweepParams::hp_riser(params, sample_rate))
        }
        MomentaryFxKind::Crush => MomentaryFxParams::Crush(CrushParams::from_map(params)),
    };
    PreparedMomentaryFxUpdate { epoch, params }
}

/// The parameter keys a Play FX type accepts.
pub(in crate::synth::engine) fn voice_param_keys(kind: MomentaryFxKind) -> &'static [&'static str] {
    match kind {
        MomentaryFxKind::Stutter => &["depthPct", "rateHz", "ratePulses"],
        MomentaryFxKind::Freeze => &["mixPct", "releaseMs"],
        MomentaryFxKind::FilterSweep | MomentaryFxKind::HpRiser => &[
            "cutoffPct",
            "resonancePct",
            "sweepInMs",
            "sweepInPulses",
            "sweepOutMs",
            "sweepOutPulses",
        ],
        MomentaryFxKind::PitchShift => &["semitones", "cents", "mixPct", "slideInMs", "slideOutMs"],
        MomentaryFxKind::TapeStop => &["stopMs", "stopPulses", "startMs", "startPulses"],
        MomentaryFxKind::Reverse => &["lengthMs", "lengthPulses", "mixPct"],
        MomentaryFxKind::TranceGate => &["rateHz", "ratePulses", "depthPct", "smoothPct"],
        MomentaryFxKind::DubThrow => &["delayMs", "timePulses", "feedbackPct", "mixPct"],
        MomentaryFxKind::Wash => &["sizePct", "mixPct", "releaseMs"],
        MomentaryFxKind::Crush => &["bits", "rateDiv", "mixPct"],
    }
}
