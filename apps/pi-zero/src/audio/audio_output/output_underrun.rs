use cpal::StreamError;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;

static OUTPUT_UNDERRUNS: AtomicU32 = AtomicU32::new(0);
static LOGGED_UNDERRUNS: AtomicU32 = AtomicU32::new(0);
static MIRROR_UNDERRUNS: AtomicU32 = AtomicU32::new(0);
static LOGGED_MIRROR_UNDERRUNS: AtomicU32 = AtomicU32::new(0);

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

/// Counts a mirror stream's `OutputUnderrun` for the log only, never for CPU Guard; false for any
/// other error.
pub(super) fn count_mirror_underrun(error: &StreamError) -> bool {
    if !matches!(error, StreamError::OutputUnderrun) {
        return false;
    }
    MIRROR_UNDERRUNS.fetch_add(1, Ordering::Relaxed);
    true
}

/// Logs, off the audio thread, how many output underruns ALSA recovered since the last line.
pub(super) fn log_output_underruns() {
    let total = OUTPUT_UNDERRUNS.load(Ordering::Relaxed);
    let new = total.wrapping_sub(LOGGED_UNDERRUNS.swap(total, Ordering::Relaxed));
    let mirror_total = MIRROR_UNDERRUNS.load(Ordering::Relaxed);
    let mirror_new =
        mirror_total.wrapping_sub(LOGGED_MIRROR_UNDERRUNS.swap(mirror_total, Ordering::Relaxed));
    if let Some(line) = underrun_log_line(new, total, mirror_new, mirror_total) {
        eprintln!("{line}");
    }
}

fn underrun_log_line(new: u32, total: u32, mirror_new: u32, mirror_total: u32) -> Option<String> {
    (new > 0 || mirror_new > 0).then(|| {
        format!(
            "audio output underruns: {new} new, {total} since start; \
             mirror {mirror_new} new, {mirror_total} since start"
        )
    })
}

#[cfg(test)]
mod tests {
    use super::{count_mirror_underrun, underrun_log_line, OutputUnderruns};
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

    #[test]
    fn a_mirror_underrun_counts_for_the_log_but_reaches_no_stream() {
        let main = OutputUnderruns::default();
        assert!(count_mirror_underrun(&StreamError::OutputUnderrun));
        assert!(!count_mirror_underrun(&StreamError::Fault("fault".into())));
        assert!(!main.take(), "a mirror underrun is no CPU Guard miss");
    }

    #[test]
    fn the_log_line_names_the_mirror_underruns_too() {
        assert_eq!(underrun_log_line(0, 4, 0, 2), None);
        assert_eq!(
            underrun_log_line(1, 5, 0, 2).as_deref(),
            Some("audio output underruns: 1 new, 5 since start; mirror 0 new, 2 since start")
        );
        assert_eq!(
            underrun_log_line(0, 5, 3, 5).as_deref(),
            Some("audio output underruns: 0 new, 5 since start; mirror 3 new, 5 since start")
        );
    }
}
