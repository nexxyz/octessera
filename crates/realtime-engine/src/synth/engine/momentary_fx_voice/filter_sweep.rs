use super::octave_sweep::{OctaveSweep, OctaveSweepParams};
use super::{pct_param, MsRange, SyncedLen};
use crate::synth::runtime_state::BiquadState;
use crate::synth::types::FilterType;
use serde_json::Value;
use std::collections::BTreeMap;

const OPEN_CUTOFF_HZ: f32 = 20_000.0;
const SWEEP_MS: MsRange = (10.0, 3_000.0);

impl OctaveSweepParams {
    /// Cutoff 0 targets 120 Hz and 100 targets 8 kHz, evenly in octaves.
    pub(super) fn filter_sweep(params: &BTreeMap<String, Value>, sample_rate: u32) -> Self {
        let len = |pulses_key, ms_key, fallback| {
            SyncedLen::note_or_ms(params, pulses_key, ms_key, fallback, SWEEP_MS, sample_rate)
        };
        let target_hz = 120.0 * (8_000.0_f32 / 120.0).powf(pct_param(params, "cutoffPct", 76.0));
        Self {
            target_octaves: (target_hz / OPEN_CUTOFF_HZ).log2(),
            q: 0.5 + pct_param(params, "resonancePct", 70.0) * 11.5,
            sweep_in: len("sweepInPulses", "sweepInMs", 200.0),
            sweep_out: len("sweepOutPulses", "sweepOutMs", 500.0),
        }
    }
}

/// A lowpass that starts fully open and sweeps down to the target cutoff.
#[derive(Clone, Debug)]
pub(in crate::synth::engine) struct FilterSweepVoice {
    pub(in crate::synth::engine) sweep: OctaveSweep,
    pub(in crate::synth::engine) filt_l: BiquadState,
    pub(in crate::synth::engine) filt_r: BiquadState,
    sample_rate: u32,
}

impl FilterSweepVoice {
    pub(super) fn new(params: OctaveSweepParams, sample_rate: u32) -> Self {
        Self {
            sweep: OctaveSweep::new(params, (SWEEP_MS, SWEEP_MS), sample_rate),
            filt_l: BiquadState::new(),
            filt_r: BiquadState::new(),
            sample_rate,
        }
    }

    pub(super) fn cutoff(&self) -> f32 {
        OPEN_CUTOFF_HZ * self.sweep.octaves().exp2()
    }

    pub(super) fn process(&mut self, left: f32, right: f32) -> (f32, f32) {
        self.sweep.advance();
        let (_, q) = self.sweep.glided_target();
        self.filt_l
            .prepare(FilterType::Lowpass, self.cutoff(), q, self.sample_rate);
        self.filt_r.prepare_like(&self.filt_l);
        (
            self.filt_l.process_prepared(left),
            self.filt_r.process_prepared(right),
        )
    }
}
