use playback_runtime::AudioOptimization;
use realtime_engine::synth::AutoStartLoads;
use std::time::Duration;

/// Lead time between a pulse and its sequenced output: the smallest delay that logged no late
/// timed events in 2-minute board sweeps (2026-10-29) plus about 1 ms for rarer stragglers.
pub(crate) fn sequenced_output_delay(optimization: AudioOptimization) -> Duration {
    #[cfg(board_not_orange)]
    let micros = match optimization {
        AudioOptimization::Latency => 8_800,
        AudioOptimization::Capacity => 17_000,
    };
    #[cfg(board_orange)]
    let micros = match optimization {
        AudioOptimization::Latency => 4_500,
        AudioOptimization::Capacity => 11_000,
    };
    Duration::from_micros(micros)
}

/// The Jack stream's geometry and Auto Polyphony's start loads for each Audio Optimization mode;
/// the numbers differ per board. The 0.9.6 load ramps, with the factory patch's bus FX, set the
/// start loads below the loads where a board first underran or missed quanta: in Latency the
/// render ratio, from 0.79 on the Raspberry and 0.89 on the Orange; in Capacity the workers'
/// utilization, from about 0.73 on both. The 0.9.7 heavy-FX ramps lowered Balanced: Capacity
/// missed quanta from a worker utilization of 0.60. Any miss also lowers the start load at once.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct AudioProfile {
    pub(super) optimization: AudioOptimization,
    pub(super) output_buffer_frames: u32,
    pub(super) expected_alsa_period_frames: u32,
    pub(super) internal_block_frames: usize,
    pub(super) lookahead_frames: usize,
    pub(crate) auto_start_loads: AutoStartLoads,
}

impl AudioProfile {
    #[cfg(board_not_orange)]
    pub(crate) fn from_optimization(optimization: AudioOptimization) -> Self {
        match optimization {
            AudioOptimization::Latency => Self {
                optimization,
                output_buffer_frames: 256,
                expected_alsa_period_frames: 64,
                internal_block_frames: 128,
                lookahead_frames: 0,
                auto_start_loads: AutoStartLoads {
                    soft_start: 0.76,
                    balanced_start: 0.66,
                    hard_start: 0.62,
                },
            },
            AudioOptimization::Capacity => Self {
                optimization,
                output_buffer_frames: 256,
                expected_alsa_period_frames: 64,
                internal_block_frames: 256,
                lookahead_frames: 256,
                auto_start_loads: AutoStartLoads {
                    soft_start: 0.70,
                    balanced_start: 0.60,
                    hard_start: 0.56,
                },
            },
        }
    }

    #[cfg(board_orange)]
    pub(crate) fn from_optimization(optimization: AudioOptimization) -> Self {
        match optimization {
            AudioOptimization::Latency => Self {
                optimization,
                output_buffer_frames: 128,
                expected_alsa_period_frames: 32,
                internal_block_frames: 32,
                lookahead_frames: 0,
                auto_start_loads: AutoStartLoads {
                    soft_start: 0.86,
                    balanced_start: 0.76,
                    hard_start: 0.72,
                },
            },
            AudioOptimization::Capacity => Self {
                optimization,
                output_buffer_frames: 256,
                expected_alsa_period_frames: 64,
                internal_block_frames: 128,
                lookahead_frames: 128,
                auto_start_loads: AutoStartLoads {
                    soft_start: 0.70,
                    balanced_start: 0.60,
                    hard_start: 0.56,
                },
            },
        }
    }
}
