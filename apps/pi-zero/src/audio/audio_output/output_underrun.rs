use std::sync::atomic::{AtomicI64, AtomicU32, Ordering};
use std::time::Duration;

static OUTPUT_UNDERRUNS: AtomicU32 = AtomicU32::new(0);
static LOGGED_UNDERRUNS: AtomicU32 = AtomicU32::new(0);
/// The last underrun's offset from the expected playback timeline, in microseconds: positive
/// when the output played nothing for a while, negative when the timeline restarted earlier.
static LAST_UNDERRUN_OFFSET_US: AtomicI64 = AtomicI64::new(0);

/// Tells an output underrun from the callbacks' playback times: each should follow the last by
/// the frames the last callback wrote. A playback time more than one callback off that timeline
/// is only a candidate; when the next callback lands back within one callback of the timeline,
/// even by going backwards from the late timestamp, it was timestamp jitter. When the next one
/// stays off by more, the output played nothing meanwhile (late) or ALSA restarted the stream
/// (early), and that is an underrun.
#[derive(Default)]
pub(super) struct OutputUnderrunDetector {
    last_frames: Option<Duration>,
    /// How far the last callback's playback time was off the timeline, in nanoseconds, when it
    /// was off by more than a callback; the next callback tells whether it lasts.
    pending_offset_ns: Option<i64>,
}

impl OutputUnderrunDetector {
    /// `since_last_ns` is this callback's playback time less the last one's, signed, None on the
    /// first callback; `frames` is what this callback writes.
    pub(super) fn observe(&mut self, since_last_ns: Option<i64>, frames: Duration) -> bool {
        let last = self.last_frames.replace(frames).map(nanos);
        let (Some(last), Some(since_last)) = (last, since_last_ns) else {
            return false;
        };
        let pending = self.pending_offset_ns.take();
        let offset = pending.unwrap_or(0) + since_last - last;
        if offset.abs() <= last {
            return false;
        }
        if pending.is_none() {
            self.pending_offset_ns = Some(offset);
            return false;
        }
        LAST_UNDERRUN_OFFSET_US.store(offset / 1_000, Ordering::Relaxed);
        OUTPUT_UNDERRUNS.fetch_add(1, Ordering::Relaxed);
        true
    }
}

fn nanos(duration: Duration) -> i64 {
    i64::try_from(duration.as_nanos()).unwrap_or(i64::MAX)
}

/// This playback time less the last one, in signed nanoseconds; never panics on a backwards
/// timestamp.
pub(super) fn signed_nanos_since(
    playback: &cpal::StreamInstant,
    last: &cpal::StreamInstant,
) -> i64 {
    match playback.duration_since(last) {
        Some(forward) => nanos(forward),
        None => last.duration_since(playback).map_or(0, |back| -nanos(back)),
    }
}

/// Logs, off the audio thread, the output underruns the callback detected since the last call.
pub(super) fn log_output_underruns() {
    let count = OUTPUT_UNDERRUNS.load(Ordering::Relaxed);
    if LOGGED_UNDERRUNS.swap(count, Ordering::Relaxed) == count {
        return;
    }
    let offset_us = LAST_UNDERRUN_OFFSET_US.load(Ordering::Relaxed);
    if offset_us < 0 {
        eprintln!("audio output underrun #{count}: playback timeline restarted {offset_us} us");
    } else {
        eprintln!("audio output underrun #{count}: playback timeline stepped +{offset_us} us");
    }
}

#[cfg(test)]
mod tests {
    use super::OutputUnderrunDetector;
    use std::time::Duration;

    const PERIOD: Duration = Duration::from_micros(1_333);
    const P: i64 = 1_333_000;

    fn detector() -> OutputUnderrunDetector {
        let mut detector = OutputUnderrunDetector::default();
        assert!(!detector.observe(None, PERIOD));
        assert!(!detector.observe(Some(P), PERIOD));
        detector
    }

    fn gaps(detector: &mut OutputUnderrunDetector, gaps: &[i64]) -> Vec<bool> {
        gaps.iter()
            .map(|&gap| detector.observe(Some(gap), PERIOD))
            .collect()
    }

    #[test]
    fn steady_callbacks_and_small_jitter_are_no_underrun() {
        let mut detector = detector();
        assert_eq!(gaps(&mut detector, &[P, 2 * P, 0, P]), [false; 4]);
    }

    #[test]
    fn a_late_playback_time_that_recovers_is_no_underrun() {
        let mut detector = detector();
        let late_and_back = [P + 3 * P / 2, P - 3 * P / 2, P, P + 3 * P, P - 3 * P, P];
        assert_eq!(gaps(&mut detector, &late_and_back), [false; 6]);
    }

    #[test]
    fn a_lasting_step_in_the_timeline_is_one_underrun() {
        let mut detector = detector();
        assert_eq!(
            gaps(&mut detector, &[4 * P, P, P, P]),
            [false, true, false, false]
        );
    }

    #[test]
    fn a_step_the_next_callback_only_partly_takes_back_is_an_underrun() {
        let mut detector = detector();
        assert_eq!(gaps(&mut detector, &[6 * P, -P]), [false, true]);
    }

    #[test]
    fn a_restart_far_before_the_timeline_is_one_underrun() {
        let mut detector = detector();
        assert_eq!(gaps(&mut detector, &[-40 * P, P, P]), [false, true, false]);
    }
}
