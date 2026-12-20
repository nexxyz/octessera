use std::time::Duration;

/// Tells an output underrun from the callbacks' playback times: they follow each other by the
/// frames each callback wrote, so a playback time earlier than the last one (ALSA restarted the
/// stream) or more than one more callback's worth later (the output played nothing meanwhile)
/// means the output ran dry.
#[derive(Default)]
pub(super) struct OutputUnderrunDetector {
    last_frames: Option<Duration>,
}

impl OutputUnderrunDetector {
    /// `since_last` is this callback's playback time less the last one's, None when it went
    /// backwards; `frames` is what this callback writes.
    pub(super) fn observe(&mut self, since_last: Option<Duration>, frames: Duration) -> bool {
        let underran = self
            .last_frames
            .is_some_and(|last| since_last.is_none_or(|gap| gap > last + last));
        self.last_frames = Some(frames);
        underran
    }
}

#[cfg(test)]
mod tests {
    use super::OutputUnderrunDetector;
    use std::time::Duration;

    const PERIOD: Duration = Duration::from_micros(1_333);

    #[test]
    fn steady_callbacks_and_jitter_are_no_underrun() {
        let mut detector = OutputUnderrunDetector::default();
        assert!(!detector.observe(None, PERIOD));
        assert!(!detector.observe(Some(PERIOD), PERIOD));
        assert!(!detector.observe(Some(PERIOD * 2), PERIOD));
        assert!(!detector.observe(Some(Duration::ZERO), PERIOD));
    }

    #[test]
    fn a_restarted_or_skipped_playback_time_is_an_underrun() {
        let mut detector = OutputUnderrunDetector::default();
        detector.observe(None, PERIOD);
        assert!(detector.observe(None, PERIOD));
        assert!(detector.observe(Some(PERIOD * 3), PERIOD));
        assert!(!detector.observe(Some(PERIOD), PERIOD));
    }
}
