use super::super::super::scalar_param::ScalarMutation;
use super::{MsRange, SyncedLen};
use crate::synth::tempo_clock::DEFAULT_BPM;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OctaveSweepParams {
    pub target_octaves: f32,
    pub q: f32,
    pub sweep_in: SyncedLen,
    pub sweep_out: SyncedLen,
}

/// The sweep of Filter Sweep and HP Riser: from the filter's open end towards the target cutoff
/// while held, evenly in octaves, and back open on release. A new target glides there from the
/// current one over Sweep In, also in octaves. A Sweep In or Out set in a note value follows the
/// tempo clock from where the sweep is.
#[derive(Clone, Debug)]
pub(in crate::synth::engine) struct OctaveSweep {
    pub(super) params: OctaveSweepParams,
    /// The ms ranges of Sweep In and Out, which a note value clamps to.
    ranges: (MsRange, MsRange),
    bpm: f32,
    sample_rate: u32,
    /// The sweep's step per frame at `bpm`, in and out.
    pub(in crate::synth::engine) steps: (f32, f32),
    pub(in crate::synth::engine) pos: f32,
    glide_from: (f32, f32),
    glide_pos: f32,
    releasing: bool,
}

impl OctaveSweep {
    pub(super) fn new(
        params: OctaveSweepParams,
        ranges: (MsRange, MsRange),
        sample_rate: u32,
    ) -> Self {
        let mut sweep = Self {
            params,
            ranges,
            bpm: DEFAULT_BPM,
            sample_rate,
            steps: (0.0, 0.0),
            pos: 0.0,
            glide_from: (params.target_octaves, params.q),
            glide_pos: 1.0,
            releasing: false,
        };
        sweep.time_steps();
        sweep
    }

    fn time_steps(&mut self) {
        let frames = |len: SyncedLen, range| len.frames_within(self.bpm, self.sample_rate, range);
        self.steps = (
            1.0 / frames(self.params.sweep_in, self.ranges.0),
            1.0 / frames(self.params.sweep_out, self.ranges.1),
        );
    }

    /// A Sweep In or Out set in a note value takes the new tempo's speed from where it is.
    pub(super) fn follow_tempo(&mut self, bpm: f32) {
        if bpm == self.bpm {
            return;
        }
        self.bpm = bpm;
        if self.params.sweep_in.follows_tempo() || self.params.sweep_out.follows_tempo() {
            self.time_steps();
        }
    }

    pub(super) fn revive(&mut self, params: OctaveSweepParams) {
        let _ = self.update(params);
        self.releasing = false;
    }

    pub(super) fn update(&mut self, next: OctaveSweepParams) -> ScalarMutation {
        if self.params == next {
            return ScalarMutation::Unchanged;
        }
        if next.target_octaves != self.params.target_octaves || next.q != self.params.q {
            self.glide_from = self.glided_target();
            self.glide_pos = 0.0;
        }
        self.params = next;
        self.time_steps();
        ScalarMutation::Changed
    }

    /// The target octaves and resonance on the way from the previous target to the current one.
    pub(super) fn glided_target(&self) -> (f32, f32) {
        let (from_octaves, from_q) = self.glide_from;
        (
            from_octaves + (self.params.target_octaves - from_octaves) * self.glide_pos,
            from_q + (self.params.q - from_q) * self.glide_pos,
        )
    }

    /// Octaves from the open end at the current sweep position.
    pub(super) fn octaves(&self) -> f32 {
        self.glided_target().0 * self.pos
    }

    pub(super) fn release(&mut self) {
        self.releasing = true;
    }

    pub(super) fn finished(&self) -> bool {
        self.releasing && self.pos <= 0.0
    }

    pub(super) fn advance(&mut self) {
        self.pos = if self.releasing {
            (self.pos - self.steps.1).max(0.0)
        } else {
            (self.pos + self.steps.0).min(1.0)
        };
        if self.glide_pos < 1.0 {
            self.glide_pos = (self.glide_pos + self.steps.0).min(1.0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{OctaveSweep, OctaveSweepParams, ScalarMutation, SyncedLen};

    fn fnv(hash: u64, value: f32) -> u64 {
        (hash ^ u64::from(value.to_bits())).wrapping_mul(0x0000_0100_0000_01b3)
    }

    /// The sweep Filter Sweep and HP Riser share, frame by frame through a hold, a retarget, a
    /// step-only update, a release, a revive and the last release. It only adds and multiplies,
    /// so its bits match on every board and host.
    fn sweep_trace_hash() -> (u64, usize) {
        let first = OctaveSweepParams {
            target_octaves: -7.375,
            q: 6.25,
            sweep_in: SyncedLen::Frames(9_600.0),
            sweep_out: SyncedLen::Frames(4_800.0),
        };
        let next = OctaveSweepParams {
            target_octaves: -2.5,
            q: 1.5,
            sweep_in: SyncedLen::Frames(7_200.0),
            sweep_out: SyncedLen::Frames(2_400.0),
        };
        let range = (10.0, 3_000.0);
        let mut sweep = OctaveSweep::new(first, (range, range), 48_000);
        let mut hash = 0xcbf2_9ce4_8422_2325;
        let mut frame = 0;
        while !sweep.finished() {
            assert!(frame < 60_000, "the sweep never finished");
            match frame {
                6_000 => assert_eq!(sweep.update(next), ScalarMutation::Changed),
                10_000 => {
                    let steps_only = OctaveSweepParams {
                        sweep_in: SyncedLen::Frames(3_000.0),
                        ..next
                    };
                    assert_eq!(sweep.update(steps_only), ScalarMutation::Changed);
                }
                14_000 | 20_000 => sweep.release(),
                16_000 => sweep.revive(first),
                _ => {}
            }
            sweep.advance();
            let (octaves, q) = sweep.glided_target();
            hash = [sweep.pos, octaves, q, sweep.octaves()]
                .into_iter()
                .fold(hash, fnv);
            frame += 1;
        }
        (hash, frame)
    }

    /// Pinned from the merged sweep at origin/main 664cfa447.
    #[test]
    fn the_shared_sweep_keeps_its_bits() {
        assert_eq!(sweep_trace_hash(), (0xfcbf_9e5a_d95e_6e8b, 22_800));
    }
}
