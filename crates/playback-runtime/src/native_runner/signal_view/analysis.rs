//! A live view's analysis: reads the newest tapped samples and turns them into the picture.

use super::super::sound_analysis::{self, trace, TRIGGER_ROOM, WINDOW};
use super::spectrum::SpectrumHistory;
use super::{LiveView, VisualKind, READ, STEP};
use crate::oled_frame::{OledSignalVisual, SIGNAL_WIDTH};
use realtime_engine::synth::SignalTap;
use std::sync::Arc;

/// One analysis of a live run, `steps` live steps after the run's previous one.
#[derive(Clone, Copy)]
pub(super) struct AnalysisJob {
    pub(super) view: LiveView,
    /// The source's sample count at the run's start; older samples are not this run's.
    pub(super) written: u64,
    pub(super) first: bool,
    pub(super) steps: usize,
}

/// The worker thread's state for one tap: its samples and the spectrum history of the run.
#[derive(Clone)]
pub(super) struct Analysis {
    tap: &'static SignalTap,
    samples: Vec<f32>,
    spectrum: SpectrumHistory,
    /// The source's count at the last read: a source that stopped writing reads as silence.
    last_written: u64,
}

impl sound_analysis::Analysis for Analysis {
    const THREAD_NAME: &'static str = "octessera-signal";
    type Job = AnalysisJob;
    type Reading = Arc<OledSignalVisual>;

    fn new(tap: &'static SignalTap) -> Self {
        Self {
            tap,
            samples: vec![0.0; READ],
            spectrum: SpectrumHistory::new(WINDOW),
            last_written: 0,
        }
    }

    fn run(&mut self, job: AnalysisJob) -> Arc<OledSignalVisual> {
        if job.first {
            self.spectrum.clear();
            self.last_written = job.written;
        }
        let samples = &mut self.samples[READ - read_length(job.view)..];
        let source = job.view.source;
        self.tap.read_latest(source, job.written, samples);
        let written = self.tap.written(source);
        if written == self.last_written {
            samples.fill(0.0);
        }
        self.last_written = written;
        let rate = self.tap.sample_rate();
        let spectrum = &mut self.spectrum;
        Arc::new(picture(job.view, samples, rate, job.steps, spectrum))
    }
}

/// How many of the newest tapped samples one step of `view` reads.
fn read_length(view: LiveView) -> usize {
    match view.kind {
        VisualKind::Scope => (SIGNAL_WIDTH * view.tuning.scope_stride() + TRIGGER_ROOM).min(READ),
        VisualKind::Waterfall if view.tuning.waterfall_columns() == 2 => READ,
        VisualKind::Spectrum | VisualKind::Waterfall => WINDOW,
    }
}

/// The picture of `view` from the newest `samples` the tap took at `rate`, `steps` live steps
/// after the previous one: bars fall for every step, and a waterfall repeats its newest column
/// for the steps it missed, so its history keeps its length in time.
fn picture(
    view: LiveView,
    samples: &[f32],
    rate: u32,
    steps: usize,
    spectrum: &mut SpectrumHistory,
) -> OledSignalVisual {
    let end = samples.len();
    let newest = || &samples[end - WINDOW..];
    let columns = view.tuning.waterfall_columns();
    let missed = steps.saturating_sub(1) * columns;
    match view.kind {
        VisualKind::Scope => trace(samples, SIGNAL_WIDTH, view.tuning.scope_stride())
            .map_or(OledSignalVisual::Flat, |points| OledSignalVisual::Scope {
                points,
            }),
        VisualKind::Spectrum => {
            spectrum.spectrum(newest(), rate, view.tuning.spectrum_bands(), steps)
        }
        VisualKind::Waterfall if columns == 2 => {
            let back = (rate as usize * STEP.as_millis() as usize / 2000).min(end - WINDOW);
            let older = &samples[end - WINDOW - back..end - back];
            spectrum.waterfall(&[older, newest()], rate, view.rows, missed)
        }
        VisualKind::Waterfall => spectrum.waterfall(&[newest()], rate, view.rows, missed),
    }
}
