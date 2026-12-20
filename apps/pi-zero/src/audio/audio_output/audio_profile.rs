use playback_runtime::AudioOptimization;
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

/// The Jack stream's geometry and the engine's voice cap for each Audio Optimization mode; the
/// numbers differ per board. The caps stay below the voice counts where the 0.9.6 load ramps,
/// with the factory patch's bus FX, first underran or missed quanta: Raspberry from about 71
/// voices in Latency and 96 in Capacity, Orange from about 111 and 148.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct AudioProfile {
    pub(super) optimization: AudioOptimization,
    pub(super) output_buffer_frames: u32,
    pub(super) expected_alsa_period_frames: u32,
    pub(super) internal_block_frames: usize,
    pub(super) lookahead_frames: usize,
    pub(super) voice_cap: usize,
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
                voice_cap: 64,
            },
            AudioOptimization::Capacity => Self {
                optimization,
                output_buffer_frames: 256,
                expected_alsa_period_frames: 64,
                internal_block_frames: 256,
                lookahead_frames: 256,
                voice_cap: 80,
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
                voice_cap: 96,
            },
            AudioOptimization::Capacity => Self {
                optimization,
                output_buffer_frames: 256,
                expected_alsa_period_frames: 64,
                internal_block_frames: 128,
                lookahead_frames: 128,
                voice_cap: 128,
            },
        }
    }
}
