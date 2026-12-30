//! The signals somebody listens to, carried from the audio thread to their readers through a
//! preallocated lock-free ring per source, and how loud each source plays. The audio side writes
//! once per block, and only what somebody asked for.

use super::types::{BUS_COUNT, INSTRUMENT_SLOT_COUNT};
use std::sync::atomic::{AtomicBool, AtomicU16, AtomicU32, AtomicU64, Ordering};

const RING_CAPACITY: usize = 8192;
const FIRST_INSTRUMENT: usize = 1;
const FIRST_BUS: usize = FIRST_INSTRUMENT + INSTRUMENT_SLOT_COUNT;
const SOURCE_COUNT: usize = FIRST_BUS + BUS_COUNT;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SignalSource {
    /// The final stereo mix the outputs play.
    Master,
    /// An instrument slot's own output, before its volume, momentary FX and route.
    Instrument(usize),
    /// An FX bus chain's output, before its momentary FX, pan and volume.
    Bus(usize),
}

impl SignalSource {
    fn index(self) -> Option<usize> {
        match self {
            Self::Master => Some(0),
            Self::Instrument(slot) if slot < INSTRUMENT_SLOT_COUNT => Some(FIRST_INSTRUMENT + slot),
            Self::Bus(bus) if bus < BUS_COUNT => Some(FIRST_BUS + bus),
            Self::Instrument(_) | Self::Bus(_) => None,
        }
    }
}

/// A set of sources; one that does not exist is never in it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SignalSet(u16);

impl SignalSet {
    pub fn with(self, source: SignalSource) -> Self {
        Self(self.0 | source.index().map_or(0, |index| 1 << index))
    }

    pub fn contains(self, source: SignalSource) -> bool {
        source.index().is_some_and(|index| self.0 & 1 << index != 0)
    }

    pub fn is_empty(self) -> bool {
        self.0 == 0
    }
}

impl From<SignalSource> for SignalSet {
    fn from(source: SignalSource) -> Self {
        Self::default().with(source)
    }
}

/// Who listens. Each selects its sources without regard to the other's.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SignalListener {
    Display,
    Layers,
}

struct SignalRing {
    written: AtomicU64,
    samples: [AtomicU32; RING_CAPACITY],
}

pub struct SignalTap {
    selected: [AtomicU16; 2],
    sample_rate: AtomicU32,
    rings: [SignalRing; SOURCE_COUNT],
    measures_peaks: AtomicBool,
    /// Each source's loudest sample since the last `take_peak` as its bits plus one, 0 while none
    /// was measured: positive floats sort like their bits.
    peaks: [AtomicU32; SOURCE_COUNT],
}

static MASTER_SIGNAL_TAP: SignalTap = SignalTap::new();

/// The process's tap: every engine source and engine writes the selected signals into it.
pub fn master_signal_tap() -> &'static SignalTap {
    &MASTER_SIGNAL_TAP
}

impl Default for SignalTap {
    fn default() -> Self {
        Self::new()
    }
}

impl SignalTap {
    pub const fn new() -> Self {
        Self {
            selected: [const { AtomicU16::new(0) }; 2],
            sample_rate: AtomicU32::new(0),
            rings: [const {
                SignalRing {
                    written: AtomicU64::new(0),
                    samples: [const { AtomicU32::new(0) }; RING_CAPACITY],
                }
            }; SOURCE_COUNT],
            measures_peaks: AtomicBool::new(false),
            peaks: [const { AtomicU32::new(0) }; SOURCE_COUNT],
        }
    }

    /// Writes to every memory page of the rings. The system maps a page of a zeroed static only at
    /// its first write, a page fault that the audio thread would otherwise take in the middle of a
    /// block, for up to eight pages of each ring a listener selects.
    pub fn touch_rings(&self) {
        const SAMPLES_PER_PAGE: usize = 4096 / size_of::<AtomicU32>();
        for ring in &self.rings {
            for sample in ring.samples.iter().step_by(SAMPLES_PER_PAGE) {
                sample.fetch_or(0, Ordering::Relaxed);
            }
            ring.written.fetch_or(0, Ordering::Relaxed);
        }
    }

    /// Taps `sources` for `listener` from now on, in place of those it selected before.
    pub fn select(&self, listener: SignalListener, sources: SignalSet) {
        self.selected[listener as usize].store(sources.0, Ordering::Relaxed);
    }

    /// The sources the audio side should write, whoever listens.
    pub fn selected(&self) -> SignalSet {
        let [display, layers] = &self.selected;
        SignalSet(display.load(Ordering::Relaxed) | layers.load(Ordering::Relaxed))
    }

    /// Starts or stops measuring how loud every source plays.
    pub fn measure_peaks(&self, on: bool) {
        if on && !self.measures_peaks() {
            for peak in &self.peaks {
                peak.store(0, Ordering::Relaxed);
            }
        }
        self.measures_peaks.store(on, Ordering::Relaxed);
    }

    /// Whether the audio side should measure peaks.
    pub fn measures_peaks(&self) -> bool {
        self.measures_peaks.load(Ordering::Relaxed)
    }

    /// Notes the loudest sample of one block of `source` as the mix hears it: an instrument or
    /// bus after its momentary FX and volume, the master as the outputs play it.
    /// The caller has checked [`Self::measures_peaks`] for that block.
    pub fn raise_peak(&self, source: SignalSource, peak: f32) {
        if let Some(index) = source.index() {
            self.peaks[index].fetch_max(peak.abs().to_bits() + 1, Ordering::Relaxed);
        }
    }

    /// The loudest sample of `source` since the last call; None when no block was measured.
    pub fn take_peak(&self, source: SignalSource) -> Option<f32> {
        let bits = self.peaks[source.index()?].swap(0, Ordering::Relaxed);
        bits.checked_sub(1).map(f32::from_bits)
    }

    /// Writes one rendered block of the master mix, each frame as its mono average, while the
    /// master is selected, and its peak while peaks are measured.
    pub fn publish_master(&self, interleaved: &[f32], frames: usize, sample_rate: u32) {
        if self.measures_peaks() {
            let peak = interleaved
                .iter()
                .fold(0.0_f32, |peak, sample| peak.max(sample.abs()));
            self.raise_peak(SignalSource::Master, peak);
        }
        if !self.selected().contains(SignalSource::Master) {
            return;
        }
        let frames = frames.min(interleaved.len() / 2);
        let mono = interleaved[..frames * 2]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|[left, right]| (left + right) * 0.5);
        self.publish_mono(SignalSource::Master, mono, sample_rate);
    }

    /// Writes one rendered mono block of `source`.
    /// The caller has checked [`Self::selected`] for that block.
    pub fn publish_mono(
        &self,
        source: SignalSource,
        block: impl Iterator<Item = f32>,
        sample_rate: u32,
    ) {
        let Some(ring) = self.ring(source) else {
            return;
        };
        let mut position = ring.written.load(Ordering::Relaxed);
        for sample in block {
            let slot = position as usize % RING_CAPACITY;
            ring.samples[slot].store(sample.to_bits(), Ordering::Relaxed);
            position += 1;
        }
        self.sample_rate.store(sample_rate, Ordering::Relaxed);
        ring.written.store(position, Ordering::Release);
    }

    fn ring(&self, source: SignalSource) -> Option<&SignalRing> {
        source.index().map(|index| &self.rings[index])
    }

    /// How many samples of `source` the tap has taken in total.
    pub fn written(&self, source: SignalSource) -> u64 {
        self.ring(source)
            .map_or(0, |ring| ring.written.load(Ordering::Acquire))
    }

    /// The rate of the tapped samples, 0 before the first write.
    pub fn sample_rate(&self) -> u32 {
        self.sample_rate.load(Ordering::Relaxed)
    }

    /// Fills the end of `out` with the newest samples of `source` taken after the `since` count,
    /// oldest first, and zeroes the rest; returns how many it copied.
    pub fn read_latest(&self, source: SignalSource, since: u64, out: &mut [f32]) -> usize {
        let Some(ring) = self.ring(source) else {
            out.fill(0.0);
            return 0;
        };
        let end = ring.written.load(Ordering::Acquire);
        ring.read_before(end, since, out)
    }

    /// Fills `out` with the samples of `source` up to the `end` count, as long as the ring has them.
    pub fn read_before(&self, source: SignalSource, end: u64, out: &mut [f32]) {
        if let Some(ring) = self.ring(source) {
            ring.read_before(end, 0, out);
        }
    }
}

impl SignalRing {
    fn read_before(&self, end: u64, since: u64, out: &mut [f32]) -> usize {
        let count = end
            .saturating_sub(since)
            .min(out.len() as u64)
            .min(RING_CAPACITY as u64) as usize;
        let gap = out.len() - count;
        out[..gap].fill(0.0);
        for (index, sample) in out[gap..].iter_mut().enumerate() {
            let position = end - count as u64 + index as u64;
            let slot = position as usize % RING_CAPACITY;
            *sample = f32::from_bits(self.samples[slot].load(Ordering::Relaxed));
        }
        count
    }
}

#[cfg(test)]
mod tests;
