use super::octave_sweep::{OctaveSweep, OctaveSweepParams};
use super::{pct_param, MsRange, SyncedLen};
use crate::synth::fx::blend::lerp2;
use crate::synth::runtime_state::BiquadState;
use crate::synth::types::FilterType;
use serde_json::Value;
use std::collections::BTreeMap;
use std::f32::consts::FRAC_1_SQRT_2;

/// The open end of the sweep: a resonance-free highpass here leaves the audio untouched.
const OPEN_HZ: f32 = 20.0;
/// The wet path blends in over the first tenth of the sweep, so the filter's phase shift near
/// its open end never shows up as a step when it engages or hands back to the dry signal.
const ENGAGE_SPAN: f32 = 0.1;
const SWEEP_IN_MS: MsRange = (10.0, 8_000.0);
const SWEEP_OUT_MS: MsRange = (10.0, 3_000.0);

impl OctaveSweepParams {
    /// Cutoff 0 targets 80 Hz and 100 about 8 kHz, evenly in octaves.
    pub(super) fn hp_riser(params: &BTreeMap<String, Value>, sample_rate: u32) -> Self {
        let target_hz = 80.0 * 100.0_f32.powf(pct_param(params, "cutoffPct", 60.0));
        let len = |pulses_key, ms_key, fallback, range| {
            SyncedLen::note_or_ms(params, pulses_key, ms_key, fallback, range, sample_rate)
        };
        Self {
            target_octaves: (target_hz / OPEN_HZ).log2(),
            q: FRAC_1_SQRT_2 + pct_param(params, "resonancePct", 30.0) * 7.3,
            sweep_in: len("sweepInPulses", "sweepInMs", 2_000.0, SWEEP_IN_MS),
            sweep_out: len("sweepOutPulses", "sweepOutMs", 150.0, SWEEP_OUT_MS),
        }
    }
}

/// filter_sweep's highpass counterpart: it rises to the target cutoff, with the resonance
/// following the sweep.
#[derive(Clone, Debug)]
pub(in crate::synth::engine) struct HpRiserVoice {
    pub(super) sweep: OctaveSweep,
    pub(in crate::synth::engine) filt_l: BiquadState,
    filt_r: BiquadState,
    sample_rate: u32,
}

impl HpRiserVoice {
    pub(super) fn silence(&mut self) {
        self.filt_l = BiquadState::new();
        self.filt_r = BiquadState::new();
    }

    pub(super) fn new(params: OctaveSweepParams, sample_rate: u32) -> Self {
        Self {
            sweep: OctaveSweep::new(params, (SWEEP_IN_MS, SWEEP_OUT_MS), sample_rate),
            filt_l: BiquadState::new(),
            filt_r: BiquadState::new(),
            sample_rate,
        }
    }

    pub(super) fn cutoff(&self) -> f32 {
        OPEN_HZ * self.sweep.octaves().exp2()
    }

    pub(super) fn process(&mut self, left: f32, right: f32) -> (f32, f32) {
        self.sweep.advance();
        let q = FRAC_1_SQRT_2 + (self.sweep.glided_target().1 - FRAC_1_SQRT_2) * self.sweep.pos;
        self.filt_l
            .prepare(FilterType::Highpass, self.cutoff(), q, self.sample_rate);
        self.filt_r.prepare_like(&self.filt_l);
        let wet_l = self.filt_l.process_prepared(left);
        let wet_r = self.filt_r.process_prepared(right);
        let blend = (self.sweep.pos / ENGAGE_SPAN).min(1.0);
        lerp2((left, right), (wet_l, wet_r), blend)
    }
}
