//! Profiling build only: once a second, one `voice-load` journal line with the voices sounding,
//! the device budget CPU Guard kept while the load moved and the misses it answered, underruns
//! and missed quanta alike, for the board validation's load ramp.

use realtime_engine::synth::AudioLoadStatus;
use std::sync::Mutex;
use std::time::{Duration, Instant};

const WINDOW: Duration = Duration::from_secs(1);

static WINDOW_STATE: Mutex<VoiceLoadWindow> = Mutex::new(VoiceLoadWindow::new());

struct VoiceLoadWindow {
    started_at: Option<Instant>,
    voices: Vec<usize>,
    peak_block_voices: usize,
    budget_min: usize,
    /// The misses in this window, and the engine's count and epoch at the last status, carried
    /// into the next window.
    missed: u32,
    last_count: Option<(u32, u64)>,
}

impl VoiceLoadWindow {
    const fn new() -> Self {
        Self {
            started_at: None,
            voices: Vec::new(),
            peak_block_voices: 0,
            budget_min: usize::MAX,
            missed: 0,
            last_count: None,
        }
    }

    fn observe(&mut self, status: &AudioLoadStatus, now: Instant) -> Option<String> {
        let started_at = *self.started_at.get_or_insert(now);
        self.count_misses(status);
        self.voices.push(status.sounding_voices);
        self.peak_block_voices = self
            .peak_block_voices
            .max(status.peak.synth_voices + status.peak.sample_voices);
        self.budget_min = self.budget_min.min(status.voice_budget);
        if now.duration_since(started_at) < WINDOW {
            return None;
        }
        let line = self.line(status);
        let last_count = self.last_count;
        *self = Self::new();
        self.started_at = Some(now);
        self.last_count = last_count;
        Some(line)
    }

    /// Adds the misses since the last status: the whole count when the engine started a new miss
    /// epoch or a new engine counts from 0 again.
    fn count_misses(&mut self, status: &AudioLoadStatus) {
        let count = (status.audio_misses, status.audio_miss_epoch);
        if let Some((misses, epoch)) = self.last_count.replace(count) {
            self.missed += if count.1 == epoch && count.0 >= misses {
                count.0 - misses
            } else {
                count.0
            };
        }
    }

    fn line(&mut self, last: &AudioLoadStatus) -> String {
        self.voices.sort_unstable();
        let median = self.voices[self.voices.len() / 2];
        let max = self.voices.last().copied().unwrap_or(0);
        let worker = last
            .worker_utilization
            .map_or_else(|| "-".to_string(), |load| format!("{load:.2}"));
        format!(
            "voice-load ratio={:.2} worker={worker} voices_peak_block={} voices_median={median} voices_max={max} budget_min={} budget={} missed={}",
            last.ratio,
            self.peak_block_voices,
            self.budget_min,
            last.voice_budget,
            self.missed,
        )
    }
}

pub(super) fn observe(status: &AudioLoadStatus) {
    let Ok(mut window) = WINDOW_STATE.lock() else {
        return;
    };
    if let Some(line) = window.observe(status, Instant::now()) {
        eprintln!("{line}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn status(voices: usize, budget: usize, misses: u32) -> AudioLoadStatus {
        epoch_status(voices, budget, misses, 0)
    }

    fn epoch_status(voices: usize, budget: usize, misses: u32, epoch: u64) -> AudioLoadStatus {
        AudioLoadStatus {
            ratio: 0.8,
            worker_utilization: Some(0.7),
            missed_quantum_flash: false,
            output_clipped: false,
            block_ratio_p95: 0.0,
            block_ratio_max: 0.0,
            blocks: 0,
            control_events: 0,
            config_events: 0,
            rendered_quantums: 0,
            repeated_quantums: 0,
            dropped_quantums: 0,
            deadline_misses: 0,
            deadline_recoveries: 0,
            peak: realtime_engine::synth::BlockPeak {
                synth_voices: voices,
                ..Default::default()
            },
            sounding_voices: voices,
            voice_budget: budget,
            audio_misses: misses,
            audio_miss_epoch: epoch,
        }
    }

    #[test]
    fn one_line_a_second_sums_up_the_voices_the_budget_and_the_new_misses() {
        let start = Instant::now();
        let mut window = VoiceLoadWindow::new();
        assert_eq!(window.observe(&status(10, 96, 4), start), None);
        assert_eq!(
            window.observe(&status(30, 80, 5), start + Duration::from_millis(500)),
            None
        );
        assert_eq!(
            window.observe(&status(20, 90, 7), start + WINDOW).as_deref(),
            Some(
                "voice-load ratio=0.80 worker=0.70 voices_peak_block=30 voices_median=20 voices_max=30 budget_min=80 budget=90 missed=3"
            )
        );
        assert_eq!(
            window.observe(&status(20, 90, 9), start + WINDOW * 2).as_deref(),
            Some(
                "voice-load ratio=0.80 worker=0.70 voices_peak_block=20 voices_median=20 voices_max=20 budget_min=90 budget=90 missed=2"
            )
        );
        assert!(
            window
                .observe(&status(20, 90, 1), start + WINDOW * 3)
                .is_some_and(|line| line.ends_with(" missed=1")),
            "a new engine counts from 0"
        );
    }

    #[test]
    fn a_new_miss_epoch_inside_a_window_adds_its_count_from_0() {
        let start = Instant::now();
        let mut window = VoiceLoadWindow::new();
        window.observe(&epoch_status(10, 96, 4, 1), start);
        window.observe(
            &epoch_status(10, 96, 6, 1),
            start + Duration::from_millis(300),
        );
        window.observe(
            &epoch_status(10, 96, 1, 2),
            start + Duration::from_millis(600),
        );
        assert!(window
            .observe(&epoch_status(10, 96, 8, 3), start + WINDOW)
            .is_some_and(|line| line.ends_with(" missed=11")));
    }
}
