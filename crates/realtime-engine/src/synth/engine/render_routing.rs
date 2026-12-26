use super::*;

const FX_BUS_SPREAD_DELAY_MS: f32 = 7.0;
const FX_BUS_SPREAD_SIDE_GAIN: f32 = 0.5;
/// The side signal is high-passed here (12 dB per octave), so the bass stays centered.
const FX_BUS_SPREAD_LOW_CUT_HZ: f32 = 400.0;

/// Widens a bus by adding a delayed, high-passed copy to the left and taking it from the right.
/// The copy's phase against the direct sound turns with frequency, so neither side wins overall.
#[derive(Clone, Debug)]
pub(super) struct FxBusOutputSpreadState {
    buf: Vec<f32>,
    idx: usize,
    low_cut: BiquadState,
}

impl FxBusOutputSpreadState {
    pub(super) fn new(sample_rate: u32) -> Self {
        let len = ((FX_BUS_SPREAD_DELAY_MS / 1000.0) * sample_rate as f32)
            .round()
            .max(1.0) as usize;
        let mut low_cut = BiquadState::new();
        low_cut.prepare(
            FilterType::Highpass,
            FX_BUS_SPREAD_LOW_CUT_HZ,
            std::f32::consts::FRAC_1_SQRT_2,
            sample_rate,
        );
        Self {
            buf: vec![0.0; len],
            idx: 0,
            low_cut,
        }
    }

    pub(super) fn process(&mut self, mono: f32, spread: f32) -> (f32, f32) {
        if spread <= 0.0 {
            let (center_l, center_r) = pan_gains_float(0.5);
            return (mono * center_l, mono * center_r);
        }
        let delayed = self.buf[self.idx];
        self.buf[self.idx] = mono;
        self.idx = (self.idx + 1) % self.buf.len();
        let side = (self.low_cut.process_prepared(delayed) * spread * FX_BUS_SPREAD_SIDE_GAIN)
            .clamp(-0.5, 0.5);
        let (center_l, center_r) = pan_gains_float(0.5);
        (
            (mono * center_l + side).clamp(-1.5, 1.5),
            (mono * center_r - side).clamp(-1.5, 1.5),
        )
    }

    pub(super) fn silence(&mut self) {
        self.buf.fill(0.0);
        self.low_cut.clear_history();
    }

    #[cfg(all(test, feature = "routing-tree-executor"))]
    /// The write index, then the delay line followed by the low cut's history.
    pub(super) fn state_for_test(&self) -> (usize, Vec<f32>) {
        let history = [
            self.low_cut.x1,
            self.low_cut.x2,
            self.low_cut.y1,
            self.low_cut.y2,
        ];
        (self.idx, self.buf.iter().copied().chain(history).collect())
    }
}

impl SynthEngine {
    /// Whether a block runs the buses: while one is routed, still sounding or assigned, or has an
    /// FX that listens to a source, which it goes on following while its bus is silent.
    pub(super) fn should_process_fx_buses(&self) -> bool {
        self.routed_bus_slot_count > 0
            || self.active_bus_activity_count > 0
            || self
                .bus_mix
                .chains
                .iter()
                .any(|chain| chain.assigned_worker.is_some() || chain.listens())
    }

    pub(super) fn apply_master_fx_slots(&mut self, mut left: f32, mut right: f32) -> (f32, f32) {
        if self.master_param_glides.is_active() {
            self.master_param_glides
                .advance(&mut self.master_slot_params);
        }
        for slot_idx in self.master_active_slot_indices.iter().copied() {
            let params = self.master_slot_params[slot_idx];
            if let Some(state) = self.master_slot_state.get_mut(slot_idx) {
                (left, right) =
                    process_master_fx_slot(&params, state, left, right, self.sample_rate);
            }
        }
        (left, right)
    }

    pub(super) fn signal_present_mono(&self, sample: f32) -> bool {
        sample.abs() > 1.0e-5
    }

    pub(super) fn signal_present(&self, left: f32, right: f32) -> bool {
        self.signal_present_mono(left) || self.signal_present_mono(right)
    }
}

pub(super) fn render_bus_stereo_output(
    output: BusChainFrameOutput,
    spread_state: &mut FxBusOutputSpreadState,
    mono_pan_gains: (f32, f32),
    volume: f32,
) -> (f32, f32) {
    let (gain_l, gain_r) = if let Some(pos) = output.auto_pan_pos {
        let (auto_l, auto_r) = pan_gains_float(pos);
        let scale = std::f32::consts::SQRT_2;
        (
            auto_l * mono_pan_gains.0 * scale,
            auto_r * mono_pan_gains.1 * scale,
        )
    } else {
        mono_pan_gains
    };
    if output.spread > 0.0 {
        let (left, right) = spread_state.process(output.mono, output.spread);
        let scale = std::f32::consts::SQRT_2 * volume;
        (left * gain_l * scale, right * gain_r * scale)
    } else {
        (output.mono * gain_l * volume, output.mono * gain_r * volume)
    }
}

#[cfg(test)]
mod spread_balance_tests;
