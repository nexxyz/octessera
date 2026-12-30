//! What the listening layers hear in the signals they listen to, read on a worker thread.

use super::super::sound_analysis::{trace, Analysis, BandLevels, WINDOW};
use super::ListenTo;
use platform_core::{HeardForm, GRID_WIDTH, LAYER_COUNT};
use realtime_engine::synth::SignalTap;

/// The points of a heard wave lie this many samples apart: eight show 5 ms at 48 kHz.
const WAVE_STRIDE: usize = 32;

/// How many samples of a signal one reading covers. Readings follow one another without overlap, so
/// no sound is analyzed twice.
pub(super) const BLOCK: u64 = WINDOW as u64;

/// A block of a signal a layer is due to hear: the samples up to the `end` count.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Block {
    pub(super) form: HeardForm,
    pub(super) listen_to: ListenTo,
    pub(super) end: u64,
}

/// The block each layer is due to hear, and with what it heard in it.
pub(super) type Blocks = [Option<Block>; LAYER_COUNT];
pub(super) type EarReadings = [Option<(Block, [u8; GRID_WIDTH])>; LAYER_COUNT];

#[derive(Clone)]
pub(super) struct EarAnalysis {
    tap: &'static SignalTap,
    samples: Vec<f32>,
    bands: BandLevels,
}

impl Analysis for EarAnalysis {
    const THREAD_NAME: &'static str = "octessera-ears";
    type Job = Blocks;
    type Reading = EarReadings;

    fn new(tap: &'static SignalTap) -> Self {
        tap.touch_rings();
        Self {
            tap,
            samples: vec![0.0; WINDOW],
            bands: BandLevels::new(WINDOW),
        }
    }

    /// Reads each block once, however many layers share it.
    fn run(&mut self, blocks: Blocks) -> EarReadings {
        let mut heard: EarReadings = [None; LAYER_COUNT];
        for (index, block) in blocks.into_iter().enumerate() {
            let Some(block) = block else { continue };
            let shared = heard[..index].iter().flatten().find(|(of, _)| *of == block);
            heard[index] = match shared {
                Some(reading) => Some(*reading),
                None => self.read(block).map(|values| (block, values)),
            };
        }
        heard
    }
}

impl EarAnalysis {
    fn read(&mut self, block: Block) -> Option<[u8; GRID_WIDTH]> {
        let source = block.listen_to.signal()?;
        self.tap.read_before(source, block.end, &mut self.samples);
        if block.form == HeardForm::Wave {
            let wave = trace(&self.samples, GRID_WIDTH, WAVE_STRIDE)
                .and_then(|points| <[i8; GRID_WIDTH]>::try_from(points).ok())
                .map_or(block.form.silence(), |points| points.map(wave_value));
            return Some(wave);
        }
        let mut levels = [0; GRID_WIDTH];
        self.bands
            .read(&self.samples, self.tap.sample_rate(), &mut levels);
        Some(levels.map(|level| level / 2))
    }
}

/// A trace point, -127..=127, as a heard value with its middle line at 64.
fn wave_value(point: i8) -> u8 {
    ((i16::from(point) + 128) / 2) as u8
}
