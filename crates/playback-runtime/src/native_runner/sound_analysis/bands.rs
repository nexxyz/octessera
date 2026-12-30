use super::fft::Fft;

/// The lowest frequency the log bands show; the highest is the tapped signal's Nyquist.
pub(in crate::native_runner) const LOW_HZ: f32 = 40.0;
/// Level 0 sits this far below a full-scale sine, level 255 at it.
const FLOOR_DB: f32 = -54.0;

/// The level of each log-frequency band of a block of `size` samples.
#[derive(Clone)]
pub(in crate::native_runner) struct BandLevels {
    fft: Fft,
    size: usize,
    /// The FFT bin range of each log band, for the rate and band count in `ranges_for`.
    ranges: Vec<(usize, usize)>,
    ranges_for: (u32, usize),
}

impl BandLevels {
    pub(in crate::native_runner) fn new(size: usize) -> Self {
        Self {
            fft: Fft::new(size),
            size,
            ranges: Vec::new(),
            ranges_for: (0, 0),
        }
    }

    /// Fills `levels` with one level per log band of `samples` taken at `rate`: the loudest FFT
    /// bin in the band.
    pub(in crate::native_runner) fn read(&mut self, samples: &[f32], rate: u32, levels: &mut [u8]) {
        let bands = levels.len();
        if self.ranges_for != (rate, bands) {
            self.ranges_for = (rate, bands);
            self.ranges = band_ranges(rate, bands, self.size);
        }
        let powers = self.fft.powers(samples);
        for (level, &(first, end)) in levels.iter_mut().zip(&self.ranges) {
            let loudest = powers[first..end].iter().fold(0.0_f32, |a, b| a.max(*b));
            *level = level_of(loudest, self.size);
        }
    }
}

/// The FFT bins of `count` log-spaced bands from [`LOW_HZ`] to Nyquist, or the nearest bin
/// where a band is narrower than one; empty ranges before the tap knows its rate.
fn band_ranges(rate: u32, count: usize, size: usize) -> Vec<(usize, usize)> {
    if rate == 0 {
        return vec![(0, 0); count];
    }
    let bin_hz = rate as f32 / size as f32;
    let span = (rate as f32 / 2.0 / LOW_HZ).ln();
    let edge = |band: usize| LOW_HZ * (span * band as f32 / count as f32).exp() / bin_hz;
    let last_bin = size / 2 - 1;
    (0..count)
        .map(|band| {
            let first = (edge(band).round() as usize).clamp(1, last_bin);
            let end = (edge(band + 1).round() as usize).clamp(first + 1, last_bin + 1);
            (first, end)
        })
        .collect()
}

/// The level of a bin's power on the [`FLOOR_DB`] scale up to a full-scale sine.
fn level_of(power: f32, size: usize) -> u8 {
    let full_scale = size as f32 / 4.0;
    power_level(power / (full_scale * full_scale))
}

/// The level of a signal's peak on the same scale, full scale at 1.
pub(in crate::native_runner) fn peak_level(peak: f32) -> u8 {
    power_level(peak * peak)
}

/// The level of a power relative to full scale's.
fn power_level(power: f32) -> u8 {
    let db = 10.0 * power.max(1.0e-18).log10();
    ((db - FLOOR_DB) / -FLOOR_DB * 255.0)
        .round()
        .clamp(0.0, 255.0) as u8
}

#[cfg(test)]
mod tests;
