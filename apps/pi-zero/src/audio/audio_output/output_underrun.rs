use crate::audio_stream_health::AudioStreamHealth;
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
    /// Counts one output underrun, here and for the log.
    pub(super) fn count(&self) {
        self.0.fetch_add(1, Ordering::Relaxed);
        OUTPUT_UNDERRUNS.fetch_add(1, Ordering::Relaxed);
    }

    /// Whether an underrun came since the last call.
    pub(super) fn take(&self) -> bool {
        self.0.swap(0, Ordering::Relaxed) > 0
    }
}

/// The engine stream's error callback: an underrun counts for its data callback to pass on to
/// CPU Guard, any other error goes to the stream's health.
pub(super) fn engine_stream_error(
    error: StreamError,
    underruns: &OutputUnderruns,
    health: &AudioStreamHealth,
) {
    match error {
        StreamError::OutputUnderrun => underruns.count(),
        error => health.log(error),
    }
}

/// A mirror stream's error callback: an underrun counts for the log only, never for CPU Guard,
/// any other error goes to the stream's health.
pub(super) fn mirror_stream_error(error: StreamError, health: &AudioStreamHealth) {
    match error {
        StreamError::OutputUnderrun => {
            MIRROR_UNDERRUNS.fetch_add(1, Ordering::Relaxed);
        }
        error => health.log(error),
    }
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
    use super::{
        engine_stream_error, mirror_stream_error, underrun_log_line, OutputUnderruns,
        MIRROR_UNDERRUNS,
    };
    use crate::audio_stream_health::{AudioStreamHealth, AudioStreamStatus};
    use cpal::StreamError;
    use std::sync::atomic::Ordering;

    #[test]
    fn an_underrun_reaches_the_data_callback_once() {
        let underruns = OutputUnderruns::default();
        assert!(!underruns.take());
        underruns.count();
        underruns.count();
        assert!(underruns.take(), "two before one callback are one miss");
        assert!(!underruns.take());
    }

    #[test]
    fn each_stream_counts_its_own_underruns() {
        let main = OutputUnderruns::default();
        let other = OutputUnderruns::default();
        other.count();
        assert!(!main.take());
        assert!(other.take());
    }

    #[test]
    fn an_engine_stream_underrun_reaches_its_data_callback_and_faults_nothing() {
        let underruns = OutputUnderruns::default();
        let health = AudioStreamHealth::new("Jack".into());
        engine_stream_error(StreamError::OutputUnderrun, &underruns, &health);
        assert!(underruns.take());
        assert_eq!(health.external_status(), AudioStreamStatus::Healthy);
    }

    #[test]
    fn a_mirror_underrun_counts_for_the_log_only() {
        let health = AudioStreamHealth::optional("USB".into());
        let before = MIRROR_UNDERRUNS.load(Ordering::Relaxed);
        mirror_stream_error(StreamError::OutputUnderrun, &health);
        assert_eq!(
            MIRROR_UNDERRUNS.load(Ordering::Relaxed),
            before.wrapping_add(1)
        );
        assert_eq!(health.external_status(), AudioStreamStatus::Healthy);
    }

    #[test]
    fn other_stream_errors_go_to_the_stream_health() {
        let underruns = OutputUnderruns::default();
        let engine_health = AudioStreamHealth::new("Jack".into());
        engine_stream_error(StreamError::DeviceNotAvailable, &underruns, &engine_health);
        assert!(!underruns.take());
        assert_ne!(engine_health.external_status(), AudioStreamStatus::Healthy);
        let mirror_health = AudioStreamHealth::optional("USB".into());
        mirror_stream_error(StreamError::DeviceNotAvailable, &mirror_health);
        assert_ne!(mirror_health.external_status(), AudioStreamStatus::Healthy);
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
