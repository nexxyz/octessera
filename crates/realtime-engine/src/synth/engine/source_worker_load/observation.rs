pub(in crate::synth::engine) const EWMA_SCALE: u64 = 1_000_000;
pub(in crate::synth::engine) const EWMA_WINDOW_NS: u64 = 250_000_000;

/// How busy the workers are: each worker's render time per quantum, averaged over about 250 ms.
pub(in crate::synth::engine) struct SourceWorkerLoad {
    quantum_ns: u64,
    pub(in crate::synth::engine) ewma_coefficient_ppm: u32,
    busy_ns_ewma: [u64; super::SOURCE_WORKER_COUNT],
}

impl SourceWorkerLoad {
    pub(in crate::synth::engine) fn new(frames: usize, sample_rate: u32) -> Self {
        let quantum_ns = render_quantum_ns(frames, sample_rate);
        Self {
            quantum_ns,
            ewma_coefficient_ppm: ewma_coefficient_ppm(quantum_ns),
            busy_ns_ewma: [0; super::SOURCE_WORKER_COUNT],
        }
    }

    /// Takes both workers' render times for one quantum and returns the busier worker's share of
    /// the quantum in millionths.
    pub(in crate::synth::engine) fn observe_quantum(
        &mut self,
        busy_ns: [u64; super::SOURCE_WORKER_COUNT],
    ) -> u32 {
        for (average, busy_ns) in self.busy_ns_ewma.iter_mut().zip(busy_ns) {
            *average = ewma(*average, busy_ns, self.ewma_coefficient_ppm);
        }
        let busy_ns = self.busy_ns_ewma[0].max(self.busy_ns_ewma[1]);
        ((u128::from(busy_ns) * u128::from(EWMA_SCALE)) / u128::from(self.quantum_ns.max(1)))
            .min(u128::from(u32::MAX)) as u32
    }
}

pub(in crate::synth::engine) fn render_quantum_ns(frames: usize, sample_rate: u32) -> u64 {
    if sample_rate == 0 {
        return 0;
    }
    ((frames as u128 * 1_000_000_000_u128) / u128::from(sample_rate)).min(u128::from(u64::MAX))
        as u64
}

pub(in crate::synth::engine) fn ewma_coefficient_ppm(quantum_ns: u64) -> u32 {
    ((quantum_ns.min(EWMA_WINDOW_NS) as u128 * u128::from(EWMA_SCALE)) / u128::from(EWMA_WINDOW_NS))
        as u32
}

fn ewma(previous: u64, sample: u64, coefficient_ppm: u32) -> u64 {
    if sample >= previous {
        previous.saturating_add(
            (((sample - previous) as u128 * u128::from(coefficient_ppm)) / u128::from(EWMA_SCALE))
                as u64,
        )
    } else {
        previous.saturating_sub(
            (((previous - sample) as u128 * u128::from(coefficient_ppm)) / u128::from(EWMA_SCALE))
                as u64,
        )
    }
}
