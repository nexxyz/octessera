//! Profiling build only: once a second, one `vcap-load` journal line with what the voice cap and
//! Auto Polyphony did while the load moved, for the board validation's load ramp.

use realtime_engine::synth::AudioLoadStatus;
use std::sync::Mutex;
use std::time::{Duration, Instant};

const WINDOW: Duration = Duration::from_secs(1);

static WINDOW_STATE: Mutex<VoiceCapLoadWindow> = Mutex::new(VoiceCapLoadWindow::new());

struct VoiceCapLoadWindow {
    started_at: Option<Instant>,
    voices: Vec<usize>,
    peak_block_voices: usize,
    budget_min: usize,
    misses_at_start: u64,
}

impl VoiceCapLoadWindow {
    const fn new() -> Self {
        Self {
            started_at: None,
            voices: Vec::new(),
            peak_block_voices: 0,
            budget_min: usize::MAX,
            misses_at_start: 0,
        }
    }

    fn observe(&mut self, status: &AudioLoadStatus, now: Instant) -> Option<String> {
        let started_at = *self.started_at.get_or_insert_with(|| {
            self.misses_at_start = status.deadline_misses;
            now
        });
        self.voices.push(status.sounding_voices);
        self.peak_block_voices = self
            .peak_block_voices
            .max(status.peak.synth_voices + status.peak.sample_voices);
        self.budget_min = self.budget_min.min(status.voice_budget);
        if now.duration_since(started_at) < WINDOW {
            return None;
        }
        let line = self.line(status);
        let misses = status.deadline_misses;
        *self = Self::new();
        self.started_at = Some(now);
        self.misses_at_start = misses;
        Some(line)
    }

    fn line(&mut self, last: &AudioLoadStatus) -> String {
        self.voices.sort_unstable();
        let median = self.voices[self.voices.len() / 2];
        let max = self.voices.last().copied().unwrap_or(0);
        let worker = last
            .worker_utilization
            .map_or_else(|| "-".to_string(), |load| format!("{load:.2}"));
        format!(
            "vcap-load ratio={:.2} worker={worker} voices_peak_block={} voices_median={median} voices_max={max} budget_min={} budget={} cap={} missed={}",
            last.ratio,
            self.peak_block_voices,
            self.budget_min,
            last.voice_budget,
            last.voice_cap,
            last.deadline_misses.saturating_sub(self.misses_at_start),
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

    fn status(voices: usize, budget: usize, misses: u64) -> AudioLoadStatus {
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
            deadline_misses: misses,
            deadline_recoveries: 0,
            peak: realtime_engine::synth::BlockPeak {
                synth_voices: voices,
                ..Default::default()
            },
            sounding_voices: voices,
            voice_budget: budget,
            voice_cap: 96,
        }
    }

    #[test]
    fn one_line_a_second_sums_up_the_voices_the_budget_and_the_new_misses() {
        let start = Instant::now();
        let mut window = VoiceCapLoadWindow::new();
        assert_eq!(window.observe(&status(10, 96, 4), start), None);
        assert_eq!(
            window.observe(&status(30, 80, 5), start + Duration::from_millis(500)),
            None
        );
        assert_eq!(
            window.observe(&status(20, 90, 7), start + WINDOW).as_deref(),
            Some(
                "vcap-load ratio=0.80 worker=0.70 voices_peak_block=30 voices_median=20 voices_max=30 budget_min=80 budget=90 cap=96 missed=3"
            )
        );
        assert_eq!(
            window.observe(&status(20, 90, 9), start + WINDOW * 2).as_deref(),
            Some(
                "vcap-load ratio=0.80 worker=0.70 voices_peak_block=20 voices_median=20 voices_max=20 budget_min=90 budget=90 cap=96 missed=2"
            )
        );
    }
}
