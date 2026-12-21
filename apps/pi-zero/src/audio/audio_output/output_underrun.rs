use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::time::Duration;

static OUTPUT_UNDERRUNS: AtomicU32 = AtomicU32::new(0);
static LOGGED_UNDERRUNS: AtomicU32 = AtomicU32::new(0);
/// The last underrun's step in the playback timeline, in microseconds; `u64::MAX` when the
/// timeline went backwards.
static LAST_UNDERRUN_STEP_US: AtomicU64 = AtomicU64::new(0);

/// Tells an output underrun from the callbacks' playback times: they follow each other by the
/// frames each callback wrote, so a playback time earlier than the last one (ALSA restarted the
/// stream) or a timeline that stays more than one callback's worth late (the output played
/// nothing meanwhile) means the output ran dry. A late playback time the next callback takes
/// back is timestamp jitter, not an underrun.
#[derive(Default)]
pub(super) struct OutputUnderrunDetector {
    last_frames: Option<Duration>,
    /// How far the timeline runs late after a callback whose playback time came over a callback
    /// late, in nanoseconds; the next callback tells whether it lasts.
    pending_step_ns: Option<i64>,
}

impl OutputUnderrunDetector {
    /// `since_last` is this callback's playback time less the last one's, None when it went
    /// backwards; `frames` is what this callback writes.
    pub(super) fn observe(&mut self, since_last: Option<Duration>, frames: Duration) -> bool {
        let Some(last) = self.last_frames.replace(frames) else {
            return false;
        };
        let pending = self.pending_step_ns.take();
        let Some(gap) = since_last else {
            record_underrun(u64::MAX);
            return true;
        };
        let step = pending.unwrap_or(0) + nanos(gap) - nanos(last);
        if step <= nanos(last) {
            return false;
        }
        if pending.is_none() {
            self.pending_step_ns = Some(step);
            return false;
        }
        record_underrun(step as u64 / 1_000);
        true
    }
}

fn nanos(duration: Duration) -> i64 {
    duration.as_nanos() as i64
}

fn record_underrun(step_us: u64) {
    LAST_UNDERRUN_STEP_US.store(step_us, Ordering::Relaxed);
    OUTPUT_UNDERRUNS.fetch_add(1, Ordering::Relaxed);
}

/// Logs, off the audio thread, the output underruns the callback detected since the last call.
pub(super) fn log_output_underruns() {
    let count = OUTPUT_UNDERRUNS.load(Ordering::Relaxed);
    if LOGGED_UNDERRUNS.swap(count, Ordering::Relaxed) == count {
        return;
    }
    match LAST_UNDERRUN_STEP_US.load(Ordering::Relaxed) {
        u64::MAX => eprintln!("audio output underrun #{count}: playback timeline restarted"),
        step_us => {
            eprintln!("audio output underrun #{count}: playback timeline stepped {step_us} us")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::OutputUnderrunDetector;
    use std::time::Duration;

    const PERIOD: Duration = Duration::from_micros(1_333);

    fn steady(detector: &mut OutputUnderrunDetector) {
        assert!(!detector.observe(None, PERIOD));
        assert!(!detector.observe(Some(PERIOD), PERIOD));
    }

    #[test]
    fn steady_callbacks_and_small_jitter_are_no_underrun() {
        let mut detector = OutputUnderrunDetector::default();
        steady(&mut detector);
        assert!(!detector.observe(Some(PERIOD * 2), PERIOD));
        assert!(!detector.observe(Some(Duration::ZERO), PERIOD));
    }

    #[test]
    fn a_late_playback_time_the_next_callback_takes_back_is_no_underrun() {
        let mut detector = OutputUnderrunDetector::default();
        steady(&mut detector);
        assert!(!detector.observe(Some(PERIOD * 5 / 2), PERIOD));
        assert!(!detector.observe(Some(Duration::ZERO), PERIOD));
        assert!(!detector.observe(Some(PERIOD), PERIOD));
        assert!(!detector.observe(Some(PERIOD * 9 / 4), PERIOD));
        assert!(!detector.observe(Some(PERIOD / 4), PERIOD));
        assert!(!detector.observe(Some(PERIOD), PERIOD));
    }

    #[test]
    fn a_lasting_step_in_the_timeline_is_one_underrun() {
        let mut detector = OutputUnderrunDetector::default();
        steady(&mut detector);
        assert!(!detector.observe(Some(PERIOD * 3), PERIOD));
        assert!(detector.observe(Some(PERIOD), PERIOD));
        assert!(!detector.observe(Some(PERIOD), PERIOD));
        assert!(!detector.observe(Some(PERIOD), PERIOD));
    }

    #[test]
    fn a_step_the_next_callback_only_partly_takes_back_is_an_underrun() {
        let mut detector = OutputUnderrunDetector::default();
        steady(&mut detector);
        assert!(!detector.observe(Some(PERIOD * 5), PERIOD));
        assert!(detector.observe(Some(PERIOD / 2), PERIOD));
    }

    #[test]
    fn a_restarted_playback_time_is_an_underrun() {
        let mut detector = OutputUnderrunDetector::default();
        steady(&mut detector);
        assert!(detector.observe(None, PERIOD));
        assert!(!detector.observe(Some(PERIOD), PERIOD));
        assert!(!detector.observe(Some(PERIOD * 4), PERIOD));
        assert!(
            detector.observe(None, PERIOD),
            "a restart while a step waits"
        );
    }
}
