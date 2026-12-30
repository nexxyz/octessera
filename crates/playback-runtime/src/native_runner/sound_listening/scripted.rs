//! A made-up sound for the fuzz tests: every source plays another tone at another level every few
//! clock pulses, the same on every run and however the pulses are read.

use super::SoundListening;
use platform_core::{BUS_COUNT, INSTRUMENT_COUNT};
use realtime_engine::synth::{SignalSource, SignalTap};

const RATE: u32 = 48_000;
const SAMPLES: usize = 512;
/// How many clock pulses a tone lasts.
const TONE: u64 = 5;

#[derive(Clone)]
pub(super) struct Script {
    pulse: u64,
}

impl SoundListening {
    pub(in crate::native_runner) fn scripted() -> Self {
        let mut sound = Self::new(Box::leak(Box::new(SignalTap::new())));
        sound.script = Some(Script { pulse: 0 });
        sound
    }

    pub(super) fn play_the_script(&mut self) {
        let Some(script) = &mut self.script else {
            return;
        };
        script.pulse += 1;
        let sources = std::iter::once(SignalSource::Master)
            .chain((0..INSTRUMENT_COUNT).map(SignalSource::Instrument))
            .chain((0..BUS_COUNT).map(SignalSource::Bus));
        for (index, source) in sources.enumerate() {
            let roll = (script.pulse / TONE + 1).wrapping_mul(0x9e37_79b9 + 2 * index as u64);
            let amplitude = [0.0, 0.01, 0.1, 0.5, 1.0][(roll >> 7) as usize % 5];
            let hz = 60.0 * 2f32.powi((roll >> 11) as i32 & 7);
            let turn = std::f32::consts::TAU * hz / RATE as f32;
            let tone = (0..SAMPLES).map(|sample| amplitude * (turn * sample as f32).sin());
            self.tap.raise_peak(source, amplitude);
            self.tap.publish_mono(source, tone, RATE);
        }
    }
}
