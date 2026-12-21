use cpal::StreamError;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;

static OUTPUT_UNDERRUNS: AtomicU32 = AtomicU32::new(0);
static LOGGED_UNDERRUNS: AtomicU32 = AtomicU32::new(0);

/// The output underruns ALSA recovered on one stream, as cpal reports them through the stream's
/// error callback, for that stream's data callback to pass on to CPU Guard.
#[derive(Clone, Default)]
pub(super) struct OutputUnderruns(Arc<AtomicU32>);

impl OutputUnderruns {
    /// Counts an `OutputUnderrun` error, here and for the log; false for any other error.
    pub(super) fn count(&self, error: &StreamError) -> bool {
        if !matches!(error, StreamError::OutputUnderrun) {
            return false;
        }
        self.0.fetch_add(1, Ordering::Relaxed);
        OUTPUT_UNDERRUNS.fetch_add(1, Ordering::Relaxed);
        true
    }

    /// Whether an underrun came since the last call.
    pub(super) fn take(&self) -> bool {
        self.0.swap(0, Ordering::Relaxed) > 0
    }
}

/// Logs, off the audio thread, how many output underruns ALSA recovered since the last line.
pub(super) fn log_output_underruns() {
    let total = OUTPUT_UNDERRUNS.load(Ordering::Relaxed);
    let new = total.wrapping_sub(LOGGED_UNDERRUNS.swap(total, Ordering::Relaxed));
    if new > 0 {
        eprintln!("audio output underruns: {new} new, {total} since start");
    }
}

#[cfg(test)]
mod tests {
    use super::OutputUnderruns;
    use cpal::StreamError;

    #[test]
    fn an_underrun_reaches_the_data_callback_once() {
        let underruns = OutputUnderruns::default();
        assert!(!underruns.take());
        assert!(underruns.count(&StreamError::OutputUnderrun));
        assert!(underruns.count(&StreamError::OutputUnderrun));
        assert!(underruns.take(), "two before one callback are one miss");
        assert!(!underruns.take());
    }

    #[test]
    fn other_stream_errors_are_no_underrun() {
        let underruns = OutputUnderruns::default();
        assert!(!underruns.count(&StreamError::DeviceNotAvailable));
        assert!(!underruns.count(&StreamError::Fault("fault".into())));
        assert!(!underruns.take());
    }

    #[test]
    fn each_stream_counts_its_own_underruns() {
        let main = OutputUnderruns::default();
        let other = OutputUnderruns::default();
        other.count(&StreamError::OutputUnderrun);
        assert!(!main.take());
        assert!(other.take());
    }
}
