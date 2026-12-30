use super::super::sound_analysis::BandLevels;
use crate::oled_frame::{OledSignalVisual, SIGNAL_BODY_HEIGHT, SIGNAL_WIDTH, SPECTRUM_BARS};

/// Per 66 ms step a bar falls this many levels (a full bar in about 0.7 s), a peak this many.
const BAR_FALL: u8 = 24;
const PEAK_FALL: u8 = 6;

/// The spectrum bars and waterfall columns of one live run; the FFT runs once per step.
#[derive(Clone)]
pub(super) struct SpectrumHistory {
    bands: BandLevels,
    bins: Vec<u8>,
    bars: Vec<u8>,
    peaks: Vec<u8>,
    /// Columns, oldest first, each a level per pixel row from the lowest bin up; room for the
    /// tallest view.
    waterfall: Vec<u8>,
}

impl SpectrumHistory {
    pub(super) fn new(size: usize) -> Self {
        Self {
            bands: BandLevels::new(size),
            bins: vec![0; SPECTRUM_BARS.max(SIGNAL_BODY_HEIGHT)],
            bars: vec![0; SPECTRUM_BARS],
            peaks: vec![0; SPECTRUM_BARS],
            waterfall: vec![0; SIGNAL_WIDTH * SIGNAL_BODY_HEIGHT],
        }
    }

    pub(super) fn clear(&mut self) {
        self.bars.fill(0);
        self.peaks.fill(0);
        self.waterfall.fill(0);
    }

    /// `bands` log-frequency bars over `samples` taken at `rate`, `steps` live steps after the
    /// previous ones: they jump up and fall gently, and a peak dot falls slower above each. Flat
    /// once everything has fallen.
    pub(super) fn spectrum(
        &mut self,
        samples: &[f32],
        rate: u32,
        bands: usize,
        steps: usize,
    ) -> OledSignalVisual {
        let bands = bands.min(SPECTRUM_BARS);
        self.bands.read(samples, rate, &mut self.bins[..bands]);
        let levels = &self.bins[..bands];
        let (bars, peaks) = (&mut self.bars[..bands], &mut self.peaks[..bands]);
        let fall = |per_step: u8| u8::try_from(usize::from(per_step) * steps).unwrap_or(u8::MAX);
        let (bar_fall, peak_fall) = (fall(BAR_FALL), fall(PEAK_FALL));
        for ((bar, peak), level) in bars.iter_mut().zip(peaks.iter_mut()).zip(levels) {
            *bar = (*level).max(bar.saturating_sub(bar_fall));
            *peak = (*bar).max(peak.saturating_sub(peak_fall));
        }
        if peaks.iter().all(|peak| *peak == 0) {
            return OledSignalVisual::Flat;
        }
        OledSignalVisual::Spectrum {
            levels: bars.to_vec(),
            peaks: peaks.to_vec(),
        }
    }

    /// Scrolls a waterfall `rows` tall one column left per block, oldest block first, and adds
    /// each block's column on the same log bins, one per pixel row; then the newest column again
    /// for each of `repeats` missed columns. Flat while the whole history is dark.
    pub(super) fn waterfall(
        &mut self,
        blocks: &[&[f32]],
        rate: u32,
        rows: usize,
        repeats: usize,
    ) -> OledSignalVisual {
        for block in blocks {
            self.bands.read(block, rate, &mut self.bins[..rows]);
            self.add_column(rows);
        }
        for _ in 0..repeats.min(SIGNAL_WIDTH) {
            self.add_column(rows);
        }
        let history = &self.waterfall[..SIGNAL_WIDTH * rows];
        if history.iter().all(|level| *level == 0) {
            return OledSignalVisual::Flat;
        }
        OledSignalVisual::Waterfall {
            levels: history.to_vec(),
        }
    }

    /// Scrolls the history one column left and adds the bins as its newest column.
    fn add_column(&mut self, rows: usize) {
        let history = &mut self.waterfall[..SIGNAL_WIDTH * rows];
        history.rotate_left(rows);
        let newest = history.len() - rows;
        history[newest..].copy_from_slice(&self.bins[..rows]);
    }
}

#[cfg(test)]
mod tests;
