//! What the runtime reads out of a tapped signal: log bands, a trace, and the worker that finds
//! them off the runtime thread. The display and the layers that listen read through the same code.

mod bands;
mod fft;
mod trace;
mod worker;

#[cfg(test)]
pub(super) use bands::LOW_HZ;
pub(super) use bands::{peak_level, BandLevels};
pub(super) use trace::trace;
pub use worker::set_signal_analysis_worker_start;
pub(super) use worker::{Analysis, Analyzer};

/// One FFT block, the newest samples of a read, about 46 ms at 44.1 kHz.
pub(super) const WINDOW: usize = 2048;
/// How far back before its start a trace looks for a trigger, about 35 ms at 44.1 kHz.
pub(super) const TRIGGER_ROOM: usize = 1536;
