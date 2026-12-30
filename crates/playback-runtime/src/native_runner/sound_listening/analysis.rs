//! What the listening layers hear in the signals they listen to, read on a worker thread.

use super::super::sound_analysis::{trace, Analysis, BandLevels, WINDOW};
use super::Ear;
use platform_core::{HeardForm, GRID_WIDTH, LAYER_COUNT};
use realtime_engine::synth::{SignalSource, SignalTap};

/// The points of a heard wave lie this many samples apart: eight show 5 ms at 48 kHz.
const WAVE_STRIDE: usize = 32;

/// What each layer listens to.
pub(super) type Ears = [Option<Ear>; LAYER_COUNT];

/// The ears a job read for and what each heard; None for one whose signal had nothing new.
pub(super) type EarReadings = (Ears, [Option<[u8; GRID_WIDTH]>; LAYER_COUNT]);

#[derive(Clone)]
pub(super) struct EarAnalysis {
    tap: &'static SignalTap,
    samples: Vec<f32>,
    bands: BandLevels,
    /// Each ear at the last job and its signal's sample count then.
    read: [Option<(Ear, u64)>; LAYER_COUNT],
}

impl Analysis for EarAnalysis {
    const THREAD_NAME: &'static str = "octessera-ears";
    type Job = Ears;
    type Reading = EarReadings;

    fn new(tap: &'static SignalTap) -> Self {
        Self {
            tap,
            samples: vec![0.0; WINDOW],
            bands: BandLevels::new(WINDOW),
            read: [None; LAYER_COUNT],
        }
    }

    /// Reads each ear's signal once, however many layers share it.
    fn run(&mut self, ears: Ears) -> EarReadings {
        let mut heard = [None; LAYER_COUNT];
        for index in 0..LAYER_COUNT {
            let same = |earlier: &usize| match (ears[*earlier], ears[index]) {
                (Some(a), Some(b)) => a.listens_like(b),
                _ => false,
            };
            heard[index] = match (0..index).find(same) {
                Some(earlier) => heard[earlier],
                None => self.hear(index, ears[index]),
            };
        }
        (ears, heard)
    }
}

impl EarAnalysis {
    fn hear(&mut self, index: usize, ear: Option<Ear>) -> Option<[u8; GRID_WIDTH]> {
        let ear = ear?;
        let source = ear.listen_to.signal()?;
        let written = self.tap.written(source);
        let read = self.read[index].replace((ear, written));
        let since = read
            .filter(|(last, _)| *last == ear)
            .map_or(ear.since, |(_, written)| written);
        (written > since).then(|| self.read_signal(ear, source))
    }

    fn read_signal(&mut self, ear: Ear, source: SignalSource) -> [u8; GRID_WIDTH] {
        self.tap.read_latest(source, ear.since, &mut self.samples);
        if ear.form == HeardForm::Wave {
            return trace(&self.samples, GRID_WIDTH, WAVE_STRIDE)
                .and_then(|points| <[i8; GRID_WIDTH]>::try_from(points).ok())
                .map_or(ear.form.silence(), |points| points.map(wave_value));
        }
        let mut levels = [0; GRID_WIDTH];
        self.bands
            .read(&self.samples, self.tap.sample_rate(), &mut levels);
        levels.map(|level| level / 2)
    }
}

/// A trace point, -127..=127, as a heard value with its middle line at 64.
fn wave_value(point: i8) -> u8 {
    ((i16::from(point) + 128) / 2) as u8
}
