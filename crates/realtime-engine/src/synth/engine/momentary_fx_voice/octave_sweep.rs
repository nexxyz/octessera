use super::super::super::scalar_param::ScalarMutation;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OctaveSweepParams {
    pub target_octaves: f32,
    pub q: f32,
    pub sweep_in_step: f32,
    pub sweep_out_step: f32,
}

/// The sweep of Filter Sweep and HP Riser: from the filter's open end towards the target cutoff
/// while held, evenly in octaves, and back open on release. A new target glides there from the
/// current one over Sweep In, also in octaves.
#[derive(Clone, Debug)]
pub(in crate::synth::engine) struct OctaveSweep {
    pub(super) params: OctaveSweepParams,
    pub(in crate::synth::engine) pos: f32,
    glide_from: (f32, f32),
    glide_pos: f32,
    releasing: bool,
}

impl OctaveSweep {
    pub(super) fn new(params: OctaveSweepParams) -> Self {
        Self {
            params,
            pos: 0.0,
            glide_from: (params.target_octaves, params.q),
            glide_pos: 1.0,
            releasing: false,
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
            (self.pos - self.params.sweep_out_step).max(0.0)
        } else {
            (self.pos + self.params.sweep_in_step).min(1.0)
        };
        if self.glide_pos < 1.0 {
            self.glide_pos = (self.glide_pos + self.params.sweep_in_step).min(1.0);
        }
    }
}
