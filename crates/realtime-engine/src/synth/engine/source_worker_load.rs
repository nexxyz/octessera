use super::bus_chain_owner::BUS_CHAIN_SLOT_COST_UNITS;

pub const SOURCE_WORKER_SYNTH_COST_UNITS: u16 = 3;
pub const SOURCE_WORKER_SAMPLE_COST_UNITS: u16 = 2;
pub(super) const SOURCE_WORKER_COUNT: usize = 2;
pub const SOURCE_WORKER_MAX_COST_UNITS: u16 = ((super::super::types::SYNTH_VOICE_LANE_CAPACITY
    / SOURCE_WORKER_COUNT)
    * SOURCE_WORKER_SYNTH_COST_UNITS as usize
    + (super::super::types::SAMPLE_VOICE_LANE_CAPACITY / SOURCE_WORKER_COUNT)
        * SOURCE_WORKER_SAMPLE_COST_UNITS as usize
    + super::super::types::BUS_COUNT
        * super::super::types::BUS_SLOTS_PER_BUS
        * BUS_CHAIN_SLOT_COST_UNITS as usize) as u16;

#[cfg(feature = "routing-tree-executor")]
mod observation;
#[cfg(all(test, feature = "routing-tree-executor"))]
pub(in crate::synth::engine) use observation::{
    ewma_coefficient_ppm, render_quantum_ns, EWMA_SCALE, EWMA_WINDOW_NS,
};
#[cfg(feature = "routing-tree-executor")]
pub(in crate::synth::engine) use observation::{SourceWorkerLoad, SourceWorkerLoadObservation};

#[cfg(feature = "routing-tree-executor")]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct SourceWorkerLoadSnapshot {
    pub quantum_ns: u64,
    pub ewma_coefficient_ppm: u32,
    pub busy_ns_ewma: [u64; SOURCE_WORKER_COUNT],
    pub observed_active_cost_units: [u16; SOURCE_WORKER_COUNT],
    pub utilization_ppm: Option<u32>,
    pub observed: [bool; SOURCE_WORKER_COUNT],
}

#[cfg(all(test, feature = "routing-tree-executor"))]
mod tests {
    use super::*;

    #[test]
    fn fixed_costs_fill_one_worker_partition() {
        assert_eq!(SOURCE_WORKER_SYNTH_COST_UNITS, 3);
        assert_eq!(SOURCE_WORKER_SAMPLE_COST_UNITS, 2);
        let expected = ((crate::synth::types::SYNTH_VOICE_LANE_CAPACITY / SOURCE_WORKER_COUNT)
            * SOURCE_WORKER_SYNTH_COST_UNITS as usize
            + (crate::synth::types::SAMPLE_VOICE_LANE_CAPACITY / SOURCE_WORKER_COUNT)
                * SOURCE_WORKER_SAMPLE_COST_UNITS as usize
            + crate::synth::types::BUS_COUNT
                * crate::synth::types::BUS_SLOTS_PER_BUS
                * BUS_CHAIN_SLOT_COST_UNITS as usize) as u16;
        assert_eq!(SOURCE_WORKER_MAX_COST_UNITS, expected);
        assert_eq!(SOURCE_WORKER_MAX_COST_UNITS, 208);
    }

    #[test]
    fn ewma_coefficient_uses_render_quantum_over_250ms() {
        for frames in [64, 128, 256, 2048] {
            for sample_rate in [44_100, 48_000] {
                let quantum_ns = render_quantum_ns(frames, sample_rate);
                let expected = ((quantum_ns as u128 * u128::from(EWMA_SCALE))
                    / u128::from(EWMA_WINDOW_NS)) as u32;
                assert_eq!(ewma_coefficient_ppm(quantum_ns), expected);
            }
        }
        assert_eq!(ewma_coefficient_ppm(EWMA_WINDOW_NS), EWMA_SCALE as u32);
        assert_eq!(ewma_coefficient_ppm(EWMA_WINDOW_NS + 1), EWMA_SCALE as u32);
    }

    #[test]
    fn paired_observations_are_applied_in_parity_order() {
        let mut first = SourceWorkerLoad::new(12000, 48_000);
        let mut second = SourceWorkerLoad::new(12000, 48_000);
        let pair = [
            SourceWorkerLoadObservation {
                dsp_duration_ns: 100_000,
                active_cost_units: 10,
            },
            SourceWorkerLoadObservation {
                dsp_duration_ns: 200_000,
                active_cost_units: 20,
            },
        ];
        assert!(first.observe_pair(pair));
        assert!(second.observe_pair([pair[0], pair[1]]));
        assert_eq!(first.snapshot(), second.snapshot());
    }

    #[test]
    fn coefficient_edges_are_exact_for_supported_quanta_and_rates() {
        let expected = [
            ((32, 44_100), 2_902),
            ((64, 44_100), 5_804),
            ((128, 44_100), 11_609),
            ((256, 44_100), 23_219),
            ((2048, 44_100), 185_759),
            ((32, 48_000), 2_666),
            ((64, 48_000), 5_333),
            ((128, 48_000), 10_666),
            ((256, 48_000), 21_333),
            ((2048, 48_000), 170_666),
        ];
        for ((frames, sample_rate), coefficient) in expected {
            assert_eq!(
                SourceWorkerLoad::new(frames, sample_rate).ewma_coefficient_ppm,
                coefficient
            );
        }
    }

    #[test]
    fn utilization_uses_the_full_render_quantum_and_max_worker() {
        let mut load = SourceWorkerLoad::new(12000, 48_000);
        assert!(load.observe_pair([
            SourceWorkerLoadObservation {
                dsp_duration_ns: 250_000_000,
                active_cost_units: 1,
            },
            SourceWorkerLoadObservation {
                dsp_duration_ns: 500_000_000,
                active_cost_units: 1,
            },
        ]));
        assert_eq!(load.snapshot().utilization_ppm, Some(2_000_000));
    }

    #[test]
    fn invalid_paired_observations_are_ignored_atomically() {
        let mut load = SourceWorkerLoad::new(128, 48_000);
        let before = load.snapshot();
        assert!(!load.observe_pair([
            SourceWorkerLoadObservation {
                dsp_duration_ns: 100,
                active_cost_units: SOURCE_WORKER_MAX_COST_UNITS + 1,
            },
            SourceWorkerLoadObservation {
                dsp_duration_ns: 200,
                active_cost_units: 2,
            },
        ]));
        assert_eq!(load.snapshot(), before);
    }

    #[test]
    fn load_math_does_not_allocate() {
        let mut load = SourceWorkerLoad::new(128, 48_000);
        let (_, allocations, deallocations) =
            crate::synth::test_allocator::count_allocations_and_deallocations(|| {
                assert!(load.observe_pair([
                    SourceWorkerLoadObservation {
                        dsp_duration_ns: 100,
                        active_cost_units: 3,
                    },
                    SourceWorkerLoadObservation {
                        dsp_duration_ns: 200,
                        active_cost_units: 2,
                    },
                ]));
                let _ = load.snapshot();
            });
        assert_eq!((allocations, deallocations), (0, 0));
    }
}
