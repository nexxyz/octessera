use super::momentary_fx_state::MomentaryFxKind;
use crate::synth::runtime_state::{ms_to_samples, BiquadState};
use crate::synth::tempo_clock::pulse_frames;
use serde_json::Value;
use std::collections::BTreeMap;

mod capture_ring;
mod crush;
mod dub_throw;
mod filter_sweep;
mod freeze;
mod hp_riser;
mod octave_sweep;
mod pitch_shift;
mod reverse;
mod stutter;
mod tape_stop;
mod trance_gate;
mod updates;
mod wash;

pub use crush::CrushParams;
use crush::CrushVoice;
pub use dub_throw::DubThrowParams;
use dub_throw::DubThrowVoice;
use filter_sweep::FilterSweepVoice;
pub use freeze::FreezeParams;
use freeze::FreezeVoice;
#[cfg(test)]
pub(super) use freeze::FREEZE_INJECT_MS;
use hp_riser::HpRiserVoice;
pub use octave_sweep::OctaveSweepParams;
pub use pitch_shift::PitchShiftParams;
use pitch_shift::PitchShiftVoice;
pub(super) use pitch_shift::PitchStopAction;
pub use reverse::ReverseParams;
use reverse::ReverseVoice;
pub use stutter::StutterParams;
use stutter::StutterVoice;
pub use tape_stop::TapeStopParams;
use tape_stop::TapeStopVoice;
pub use trance_gate::TranceGateParams;
use trance_gate::TranceGateVoice;
pub(super) use updates::{prepare_voice_update, voice_param_keys};
pub use wash::WashParams;
use wash::WashVoice;

/// Fade length for the press and release envelopes of gate, crush, dub throw and wash sends, and
/// for a releasing tail a new press retires.
pub(super) const ENVELOPE_MS: u32 = 5;
/// Fade length where a voice hands its wet path back to the dry signal.
const HANDOFF_MS: u32 = 10;

/// The DSP state of a Play FX, with its parameters next to it. The type is chosen once per frame
/// for the active effect; each type has its own frame function.
#[derive(Clone, Debug)]
pub(super) enum MomentaryFxVoice {
    Stutter(Box<StutterVoice>),
    Freeze(Box<FreezeVoice>),
    FilterSweep(Box<FilterSweepVoice>),
    PitchShift(Box<PitchShiftVoice>),
    TapeStop(Box<TapeStopVoice>),
    Reverse(Box<ReverseVoice>),
    TranceGate(Box<TranceGateVoice>),
    DubThrow(Box<DubThrowVoice>),
    Wash(Box<WashVoice>),
    HpRiser(Box<HpRiserVoice>),
    Crush(Box<CrushVoice>),
}

impl MomentaryFxVoice {
    pub(super) fn new(
        kind: MomentaryFxKind,
        params: &BTreeMap<String, Value>,
        sample_rate: u32,
    ) -> Self {
        match kind {
            MomentaryFxKind::Stutter => Self::Stutter(Box::new(StutterVoice::new(
                StutterParams::from_map(params, sample_rate),
                sample_rate,
            ))),
            MomentaryFxKind::Freeze => Self::Freeze(Box::new(FreezeVoice::new(
                FreezeParams::from_map(params, sample_rate),
                sample_rate,
            ))),
            MomentaryFxKind::FilterSweep => Self::FilterSweep(Box::new(FilterSweepVoice::new(
                OctaveSweepParams::filter_sweep(params, sample_rate),
                sample_rate,
            ))),
            MomentaryFxKind::PitchShift => Self::PitchShift(Box::new(PitchShiftVoice::new(
                PitchShiftParams::from_map(params, sample_rate),
                sample_rate,
            ))),
            MomentaryFxKind::TapeStop => Self::TapeStop(Box::new(TapeStopVoice::new(
                TapeStopParams::from_map(params, sample_rate),
                sample_rate,
            ))),
            MomentaryFxKind::Reverse => Self::Reverse(Box::new(ReverseVoice::new(
                ReverseParams::from_map(params, sample_rate),
                sample_rate,
            ))),
            MomentaryFxKind::TranceGate => Self::TranceGate(Box::new(TranceGateVoice::new(
                TranceGateParams::from_map(params, sample_rate),
                sample_rate,
            ))),
            MomentaryFxKind::DubThrow => Self::DubThrow(Box::new(DubThrowVoice::new(
                DubThrowParams::from_map(params, sample_rate),
                sample_rate,
            ))),
            MomentaryFxKind::Wash => Self::Wash(Box::new(WashVoice::new(
                WashParams::from_map(params, sample_rate),
                sample_rate,
            ))),
            MomentaryFxKind::HpRiser => Self::HpRiser(Box::new(HpRiserVoice::new(
                OctaveSweepParams::hp_riser(params, sample_rate),
                sample_rate,
            ))),
            MomentaryFxKind::Crush => Self::Crush(Box::new(CrushVoice::new(
                CrushParams::from_map(params),
                sample_rate,
            ))),
        }
    }

    pub(super) fn process(&mut self, left: f32, right: f32) -> (f32, f32) {
        match self {
            Self::Stutter(voice) => voice.process(left, right),
            Self::Freeze(voice) => voice.process(left, right),
            Self::FilterSweep(voice) => voice.process(left, right),
            Self::PitchShift(voice) => voice.process(left, right),
            Self::TapeStop(voice) => voice.process(left, right),
            Self::Reverse(voice) => voice.process(left, right),
            Self::TranceGate(voice) => voice.process(left, right),
            Self::DubThrow(voice) => voice.process(left, right),
            Self::Wash(voice) => voice.process(left, right),
            Self::HpRiser(voice) => voice.process(left, right),
            Self::Crush(voice) => voice.process(left, right),
        }
    }

    /// Times the lengths set in note values at `bpm`, the tempo clock's at the start of the block
    /// about to play; held and released voices alike.
    pub(super) fn follow_tempo(&mut self, bpm: f32) {
        match self {
            Self::Stutter(voice) => voice.follow_tempo(bpm),
            Self::TranceGate(voice) => voice.follow_tempo(bpm),
            Self::DubThrow(voice) => voice.follow_tempo(bpm),
            Self::FilterSweep(voice) => voice.sweep.follow_tempo(bpm),
            Self::HpRiser(voice) => voice.sweep.follow_tempo(bpm),
            Self::TapeStop(voice) => voice.follow_tempo(bpm),
            Self::Reverse(voice) => voice.follow_tempo(bpm),
            Self::Freeze(_) | Self::PitchShift(_) | Self::Wash(_) | Self::Crush(_) => {}
        }
    }

    /// Clears the audio the voice holds (captures, delay lines, reverb, filter history) and keeps
    /// it running, so a held effect goes on working on what comes next.
    pub(super) fn silence(&mut self) {
        match self {
            Self::Stutter(voice) => voice.silence(),
            Self::Freeze(voice) => voice.silence(),
            Self::FilterSweep(voice) => {
                voice.filt_l = BiquadState::new();
                voice.filt_r = BiquadState::new();
            }
            Self::PitchShift(voice) => voice.shifter.silence(),
            Self::TapeStop(voice) => voice.silence(),
            Self::Reverse(voice) => voice.silence(),
            Self::TranceGate(_) => {}
            Self::DubThrow(voice) => voice.silence(),
            Self::Wash(voice) => voice.silence(),
            Self::HpRiser(voice) => voice.silence(),
            Self::Crush(voice) => voice.silence(),
        }
    }

    pub(super) fn release(&mut self) {
        match self {
            Self::Stutter(voice) => voice.release(),
            Self::Freeze(voice) => voice.release(),
            Self::FilterSweep(voice) => voice.sweep.release(),
            Self::PitchShift(voice) => {
                let _ = voice.stop();
            }
            Self::TapeStop(voice) => voice.release(),
            Self::Reverse(voice) => voice.release(),
            Self::TranceGate(voice) => voice.release(),
            Self::DubThrow(voice) => voice.release(),
            Self::Wash(voice) => voice.release(),
            Self::HpRiser(voice) => voice.sweep.release(),
            Self::Crush(voice) => voice.release(),
        }
    }

    /// Hands a releasing voice the settings of a new press of its type; false for other pairs
    /// and for the types that end their release on their own schedule.
    pub(super) fn revive_with(&mut self, incoming: &Self) -> bool {
        match (self, incoming) {
            (Self::TapeStop(voice), Self::TapeStop(next)) => voice.revive(next.params),
            (Self::Reverse(voice), Self::Reverse(next)) => voice.revive(next.params),
            (Self::TranceGate(voice), Self::TranceGate(next)) => voice.revive(next.params),
            (Self::DubThrow(voice), Self::DubThrow(next)) => voice.revive(next.params),
            (Self::Wash(voice), Self::Wash(next)) => voice.revive(next.params),
            (Self::HpRiser(voice), Self::HpRiser(next)) => voice.sweep.revive(next.sweep.params),
            (Self::Crush(voice), Self::Crush(next)) => voice.revive(next.params),
            _ => return false,
        }
        true
    }

    pub(super) fn finished(&self) -> bool {
        match self {
            Self::Stutter(voice) => voice.finished(),
            Self::Freeze(voice) => voice.finished(),
            Self::FilterSweep(voice) => voice.sweep.finished(),
            Self::PitchShift(voice) => voice.finished(),
            Self::TapeStop(voice) => voice.finished(),
            Self::Reverse(voice) => voice.finished(),
            Self::TranceGate(voice) => voice.finished(),
            Self::DubThrow(voice) => voice.finished(),
            Self::Wash(voice) => voice.finished(),
            Self::HpRiser(voice) => voice.sweep.finished(),
            Self::Crush(voice) => voice.finished(),
        }
    }
}

#[cfg(test)]
impl MomentaryFxVoice {
    pub(super) fn stutter(&self) -> &StutterVoice {
        let Self::Stutter(voice) = self else {
            panic!("not a stutter voice");
        };
        voice
    }

    pub(super) fn trance_gate(&self) -> &TranceGateVoice {
        let Self::TranceGate(voice) = self else {
            panic!("not a trance_gate voice");
        };
        voice
    }

    pub(super) fn dub_throw(&self) -> &DubThrowVoice {
        let Self::DubThrow(voice) = self else {
            panic!("not a dub_throw voice");
        };
        voice
    }

    pub(super) fn freeze(&self) -> &FreezeVoice {
        let Self::Freeze(voice) = self else {
            panic!("not a freeze voice");
        };
        voice
    }

    pub(super) fn freeze_mut(&mut self) -> &mut FreezeVoice {
        let Self::Freeze(voice) = self else {
            panic!("not a freeze voice");
        };
        voice
    }

    pub(super) fn pitch(&self) -> &PitchShiftVoice {
        let Self::PitchShift(voice) = self else {
            panic!("not a pitch_shift voice");
        };
        voice
    }

    pub(super) fn pitch_mut(&mut self) -> &mut PitchShiftVoice {
        let Self::PitchShift(voice) = self else {
            panic!("not a pitch_shift voice");
        };
        voice
    }
}

/// A linear gain envelope moving toward a target by a fixed step per frame.
#[derive(Clone, Copy, Debug)]
pub(super) struct GainRamp {
    value: f32,
    step: f32,
}

impl GainRamp {
    pub(super) fn new(value: f32, ms: u32, sample_rate: u32) -> Self {
        Self {
            value,
            step: 1.0 / (sample_rate * ms / 1_000).max(1) as f32,
        }
    }

    pub(super) fn value(self) -> f32 {
        self.value
    }

    pub(super) fn toward(&mut self, target: f32) -> f32 {
        self.value = if self.value < target {
            (self.value + self.step).min(target)
        } else {
            (self.value - self.step).max(target)
        };
        self.value
    }

    fn fall_by(&mut self, step: f32) -> f32 {
        self.value = (self.value - step).max(0.0);
        self.value
    }
}

pub(super) fn param_f32(params: &BTreeMap<String, Value>, key: &str, fallback: f32) -> f32 {
    params
        .get(key)
        .and_then(Value::as_f64)
        .map(|value| value as f32)
        .filter(|value| value.is_finite())
        .unwrap_or(fallback)
}

fn pct_param(params: &BTreeMap<String, Value>, key: &str, fallback: f32) -> f32 {
    (param_f32(params, key, fallback) / 100.0).clamp(0.0, 1.0)
}

fn ms_param_len(
    params: &BTreeMap<String, Value>,
    key: &str,
    fallback: f32,
    min: f32,
    max: f32,
    sample_rate: u32,
) -> u32 {
    ms_to_samples(
        param_f32(params, key, fallback).clamp(min, max),
        sample_rate,
    )
    .max(1)
}

/// A length a Play FX row sets: fixed frames, or 24-PPQN clock pulses the voice times at the
/// engine tempo clock's tempo.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SyncedLen {
    Frames(f32),
    Pulses(f32),
}

/// The shortest and longest time a Play FX length row sets, in ms.
type MsRange = (f32, f32);

/// The longest note value a Play FX length row sends, a 4/1: HP Riser's longest Sweep In.
const LONGEST_LENGTH_PULSES: f32 = 384.0;

impl SyncedLen {
    fn pulses(params: &BTreeMap<String, Value>, key: &str, fallback: f32) -> Self {
        Self::Pulses(param_f32(params, key, fallback).round().clamp(1.0, 96.0))
    }

    /// A length row: its note value when the runtime sends `pulses_key`, else the fixed time
    /// `ms_key` within `range`.
    fn note_or_ms(
        params: &BTreeMap<String, Value>,
        pulses_key: &str,
        ms_key: &str,
        fallback_ms: f32,
        range: MsRange,
        sample_rate: u32,
    ) -> Self {
        if params.contains_key(pulses_key) {
            let pulses = param_f32(params, pulses_key, 24.0).round();
            Self::Pulses(pulses.clamp(1.0, LONGEST_LENGTH_PULSES))
        } else {
            let (min, max) = range;
            Self::Frames(ms_param_len(params, ms_key, fallback_ms, min, max, sample_rate) as f32)
        }
    }

    /// The frames at `bpm`, a note value clamped to its fixed row's `range` as a note Delay is.
    fn frames_within(self, bpm: f32, sample_rate: u32, range: MsRange) -> f32 {
        match self {
            Self::Frames(frames) => frames,
            Self::Pulses(pulses) => pulse_frames(pulses, bpm, sample_rate).clamp(
                ms_to_samples(range.0, sample_rate) as f32,
                ms_to_samples(range.1, sample_rate) as f32,
            ),
        }
    }

    fn follows_tempo(self) -> bool {
        matches!(self, Self::Pulses(_))
    }

    fn frames_at(self, bpm: f32, sample_rate: u32) -> f32 {
        match self {
            Self::Frames(frames) => frames,
            Self::Pulses(pulses) => pulse_frames(pulses, bpm, sample_rate),
        }
    }
}

#[cfg(test)]
mod tests;
