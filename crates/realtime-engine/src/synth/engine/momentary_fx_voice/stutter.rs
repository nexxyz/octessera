use super::{param_f32, pct_param, synced_len, GainRamp, ENVELOPE_MS};
use crate::synth::fx::blend::crossfade2;
use crate::synth::fx::resident_zeros;
use serde_json::Value;
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StutterParams {
    pub depth: f32,
    pub segment_len: usize,
}

impl StutterParams {
    pub(super) fn from_map(params: &BTreeMap<String, Value>, sample_rate: u32) -> Self {
        let segment_len = if params.contains_key("ratePulses") {
            synced_len(params, "ratePulses", 6.0, sample_rate)
        } else {
            sample_rate as f32 / param_f32(params, "rateHz", 8.0).clamp(1.0, 32.0)
        };
        Self {
            depth: pct_param(params, "depthPct", 100.0),
            segment_len: (segment_len as usize).clamp(48, sample_rate as usize),
        }
    }
}

/// Captures one segment of the target plus ~2 ms on press, then loops the segment with a ~2 ms
/// ease-in, crossfading the audio after each repeat into the start of the next. While it repeats
/// it goes on recording what followed the slice, up to a second, so a longer segment (a slower
/// tempo or a lower Rate) still plays the slice and what came after it; a new segment length
/// takes over at the next repeat and the slice is never caught again while held. On release the
/// repeats fade back to the dry sound over a few ms.
#[derive(Clone, Debug)]
pub(in crate::synth::engine) struct StutterVoice {
    pub(in crate::synth::engine) params: StutterParams,
    pub(in crate::synth::engine) left: Vec<f32>,
    pub(in crate::synth::engine) right: Vec<f32>,
    /// Frames of the target recorded from the press.
    pub(in crate::synth::engine) captured: usize,
    /// Where the repeat reads.
    pub(in crate::synth::engine) read: usize,
    /// The length of the repeat playing, and of the one before, whose following audio the
    /// repeat crossfades from.
    pub(in crate::synth::engine) period: usize,
    previous_period: usize,
    pub(in crate::synth::engine) ready: bool,
    ramp_len: usize,
    pub(in crate::synth::engine) ramp_pos: usize,
    /// The wet level the ease starts from: none after the capture, the old level after a change.
    ramp_from: f32,
    releasing: bool,
    release_fade: GainRamp,
}

/// The ease and seam crossfade of a `period`-frame repeat: ~2 ms, at most a quarter of it.
fn ramp_for(ramp_len: usize, period: usize) -> usize {
    ramp_len.min(period / 4)
}

impl StutterVoice {
    pub(super) fn new(params: StutterParams, sample_rate: u32) -> Self {
        let ramp_len = ((sample_rate as f32 * 0.002) as usize).max(1);
        Self {
            params,
            left: resident_zeros(sample_rate as usize + ramp_len),
            right: resident_zeros(sample_rate as usize + ramp_len),
            captured: 0,
            read: 0,
            period: 0,
            previous_period: 0,
            ready: false,
            ramp_len,
            ramp_pos: 0,
            ramp_from: 0.0,
            releasing: false,
            release_fade: GainRamp::new(1.0, ENVELOPE_MS, sample_rate),
        }
    }

    /// A new Depth eases to its level; a new segment length plays from the next repeat on.
    pub(super) fn retime(&mut self, params: StutterParams) {
        if self.ready && params.depth != self.params.depth {
            self.ramp_from = self.wet_level();
            self.ramp_pos = 0;
        }
        self.params = params;
    }

    /// The segment length asked for, within the line.
    fn segment_len(&self) -> usize {
        self.params
            .segment_len
            .min(self.left.len() - self.ramp_len)
            .max(1)
    }

    /// The longest repeat up to the segment length whose following audio is recorded.
    fn next_period(&self) -> usize {
        let segment_len = self.segment_len();
        if segment_len + ramp_for(self.ramp_len, segment_len) <= self.captured {
            return segment_len;
        }
        let fits = self.captured.saturating_sub(self.ramp_len);
        if fits >= 4 * self.ramp_len {
            fits
        } else {
            (self.captured * 4 / 5).max(1)
        }
    }

    /// The held wet level the next frame would ease from.
    fn wet_level(&self) -> f32 {
        let ramp_len = ramp_for(self.ramp_len, self.period);
        if self.ramp_pos < ramp_len {
            let ramp = self.ramp_pos as f32 / ramp_len as f32;
            self.ramp_from + (self.params.depth - self.ramp_from) * ramp
        } else {
            self.params.depth
        }
    }

    pub(super) fn silence(&mut self) {
        self.left.fill(0.0);
        self.right.fill(0.0);
    }

    pub(super) fn release(&mut self) {
        self.releasing = true;
    }

    pub(super) fn finished(&self) -> bool {
        self.releasing && (!self.ready || self.release_fade.value() <= 0.0)
    }

    pub(super) fn process(&mut self, left: f32, right: f32) -> (f32, f32) {
        let depth = if self.releasing {
            self.params.depth * self.release_fade.toward(0.0)
        } else {
            self.params.depth
        };
        if self.captured < self.left.len() {
            self.left[self.captured] = left;
            self.right[self.captured] = right;
            self.captured += 1;
        }
        if !self.ready {
            let segment_len = self.segment_len();
            if self.captured >= segment_len + ramp_for(self.ramp_len, segment_len) {
                self.ready = true;
                self.read = 0;
                self.period = segment_len;
                self.previous_period = segment_len;
                self.ramp_pos = 0;
                self.ramp_from = 0.0;
            }
            return (left, right);
        }
        let ramp_len = ramp_for(self.ramp_len, self.period);
        let read = self.read;
        let mut wet_l = self.left[read];
        let mut wet_r = self.right[read];
        let eff_wet = if self.ramp_pos < ramp_len {
            let ramp = self.ramp_pos as f32 / ramp_len as f32;
            self.ramp_pos += 1;
            self.ramp_from + (depth - self.ramp_from) * ramp
        } else {
            depth
        };
        let seam_len = ramp_for(self.ramp_len, self.period.min(self.previous_period));
        if read < seam_len {
            let fade_in = read as f32 / seam_len as f32;
            let end_read = self.previous_period + read;
            wet_l = wet_l * fade_in + self.left[end_read] * (1.0 - fade_in);
            wet_r = wet_r * fade_in + self.right[end_read] * (1.0 - fade_in);
        }
        self.read += 1;
        if self.read >= self.period {
            self.read = 0;
            self.previous_period = self.period;
            self.period = self.next_period();
        }
        crossfade2((left, right), (wet_l, wet_r), eff_wet)
    }
}
