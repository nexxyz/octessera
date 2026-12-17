use super::{param_f32, pct_param, GainRamp, SyncedLen, ENVELOPE_MS};
use crate::synth::tempo_clock::DEFAULT_BPM;
use serde_json::Value;
use std::collections::BTreeMap;

/// The shortest gate edge, even at Smooth 0, so a hard gate does not click.
const MIN_EDGE_MS: f32 = 1.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TranceGateParams {
    pub period: SyncedLen,
    pub depth: f32,
    pub smooth: f32,
}

impl TranceGateParams {
    pub(super) fn from_map(params: &BTreeMap<String, Value>, sample_rate: u32) -> Self {
        Self {
            period: if params.contains_key("rateHz") {
                SyncedLen::Frames(
                    sample_rate as f32 / param_f32(params, "rateHz", 8.0).clamp(1.0, 32.0),
                )
            } else {
                SyncedLen::pulses(params, "ratePulses", 6.0)
            },
            depth: pct_param(params, "depthPct", 100.0),
            smooth: pct_param(params, "smoothPct", 20.0),
        }
    }
}

/// A tempo-synced square gate, open for the first half of each period, with smoothstep edges.
/// It starts open at the press; Depth eases in and out so the press and release do not click.
#[derive(Clone, Debug)]
pub(in crate::synth::engine) struct TranceGateVoice {
    pub(super) params: TranceGateParams,
    /// The period in frames at `bpm`.
    pub(in crate::synth::engine) period: f32,
    bpm: f32,
    sample_rate: u32,
    pub(super) phase: f32,
    min_edge: f32,
    depth: GainRamp,
    releasing: bool,
}

impl TranceGateVoice {
    pub(super) fn new(params: TranceGateParams, sample_rate: u32) -> Self {
        Self {
            params,
            period: params.period.frames_at(DEFAULT_BPM, sample_rate),
            bpm: DEFAULT_BPM,
            sample_rate,
            phase: 0.0,
            min_edge: MIN_EDGE_MS * sample_rate as f32 / 1_000.0,
            depth: GainRamp::new(0.0, ENVELOPE_MS, sample_rate),
            releasing: false,
        }
    }

    /// A new press takes over the releasing gate; it keeps its place in the period.
    pub(super) fn revive(&mut self, params: TranceGateParams) {
        self.retime(params);
        self.releasing = false;
    }

    pub(super) fn release(&mut self) {
        self.releasing = true;
    }

    pub(super) fn finished(&self) -> bool {
        self.releasing && self.depth.value() <= 0.0
    }

    /// Keeps the gate's place within the period when the Rate changes.
    pub(super) fn retime(&mut self, params: TranceGateParams) {
        self.params = params;
        self.time_period();
    }

    /// A period set in a note value takes the new tempo's length, keeping the gate's place in it.
    pub(super) fn follow_tempo(&mut self, bpm: f32) {
        if bpm == self.bpm {
            return;
        }
        self.bpm = bpm;
        if self.params.period.follows_tempo() {
            self.time_period();
        }
    }

    fn time_period(&mut self) {
        let period = self.params.period.frames_at(self.bpm, self.sample_rate);
        self.phase = self.phase / self.period * period;
        self.period = period;
    }

    pub(super) fn process(&mut self, left: f32, right: f32) -> (f32, f32) {
        let period = self.period;
        let half = period * 0.5;
        let edge = (self.params.smooth * half * 0.5)
            .max(self.min_edge)
            .min(half * 0.5);
        let pos = self.phase;
        let open = if pos < half - edge {
            1.0
        } else if pos < half {
            1.0 - smoothstep((pos - (half - edge)) / edge)
        } else if pos < period - edge {
            0.0
        } else {
            smoothstep((pos - (period - edge)) / edge)
        };
        self.phase += 1.0;
        if self.phase >= period {
            self.phase -= period;
        }
        let depth = self.params.depth * self.depth.toward(if self.releasing { 0.0 } else { 1.0 });
        let gain = 1.0 - depth * (1.0 - open);
        (left * gain, right * gain)
    }
}

fn smoothstep(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}
