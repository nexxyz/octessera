/// Gate Threshold 0 still waits for the source to reach -60 dBFS, as the Duck's does.
const GATE_MIN_THRESHOLD: f32 = 0.001;
/// How fast the gate's reading of the source's peaks falls: slow enough to bridge the gaps
/// between the peaks of a bass note.
const PEAK_FALL_MS: f32 = 20.0;
/// A peak this low falls to 0 at once, not on into denormals.
const SILENT_PEAK: f32 = 1.0e-9;
/// An open gate stays open until the source falls below this share of Threshold, 6 dB lower, so
/// a source fading past Threshold does not make it chatter.
const CLOSE_RATIO: f32 = 0.5;
/// A closing gate is shut from -100 dB on, instead of fading on into denormals.
const SHUT_GAIN: f32 = 1.0e-5;

pub(in crate::synth) struct GateParams {
    pub(in crate::synth) threshold: f32,
    pub(in crate::synth) amount: f32,
    pub(in crate::synth) attack_ms: f32,
    pub(in crate::synth) release_ms: f32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(in crate::synth) struct GateState {
    peak: f32,
    open: bool,
    /// How far the gate is open, 0 shut to 1 open, gliding there over Attack or Release.
    gain: f32,
}

impl GateState {
    /// Moves the gate one frame along on what the source does, whether its bus sounds or not.
    pub(in crate::synth) fn follow(
        &mut self,
        source: f32,
        threshold: f32,
        attack_ms: f32,
        release_ms: f32,
        sample_rate: u32,
    ) {
        let frames = |ms: f32| (ms / 1000.0 * sample_rate as f32).max(1.0);
        let fallen = self.peak - (self.peak / frames(PEAK_FALL_MS)).max(SILENT_PEAK);
        self.peak = source.abs().min(1.0).max(fallen);
        let threshold = threshold.max(GATE_MIN_THRESHOLD);
        self.open = self.peak
            >= if self.open {
                threshold * CLOSE_RATIO
            } else {
                threshold
            };
        if self.open {
            self.gain += (1.0 - self.gain) / frames(attack_ms);
        } else {
            self.gain -= self.gain / frames(release_ms);
            if self.gain < SHUT_GAIN {
                self.gain = 0.0;
            }
        }
    }
}

pub(in crate::synth) fn process_gate(
    gate: &mut GateState,
    input: f32,
    params: &GateParams,
    source: f32,
    sample_rate: u32,
) -> f32 {
    gate.follow(
        source,
        params.threshold,
        params.attack_ms,
        params.release_ms,
        sample_rate,
    );
    input * (1.0 - params.amount * (1.0 - gate.gain))
}

#[cfg(test)]
mod tests;
