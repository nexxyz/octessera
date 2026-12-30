//! Lets layers listen to the instrument's own sound. A behavior asks for a form of it, the layer's
//! Listen To picks whose sound it is, and at each of its steps the layer gets the newest reading;
//! nothing here waits for one.

mod analysis;
mod listen_to;
mod listen_to_row;

use super::sound_analysis::{peak_level, Analyzer};
use super::NativeRunner;
use analysis::{EarAnalysis, EarReadings};
pub(super) use listen_to::ListenTo;
pub(super) use listen_to_row::{listen_to_key, parse_listen_to_key};
use platform_core::{HeardForm, GRID_WIDTH, LAYER_COUNT};
use realtime_engine::synth::{master_signal_tap, SignalListener, SignalSet, SignalTap};

/// A signal that plays nothing new for this many clock pulses is silent.
const SILENT_PULSES: u8 = 6;

/// What one layer listens to: in which form, to whom, and from which sample on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Ear {
    form: HeardForm,
    listen_to: ListenTo,
    since: u64,
}

impl Ear {
    fn listens_like(self, other: Self) -> bool {
        (self.form, self.listen_to) == (other.form, other.listen_to)
    }
}

/// What a layer heard and has not played yet.
#[derive(Clone, Copy)]
struct Heard {
    values: [u8; GRID_WIDTH],
    /// Whether a reading came since the layer's last step.
    new: bool,
    /// The clock pulses since the last reading.
    age: u8,
}

impl Heard {
    fn nothing(form: HeardForm) -> Self {
        Self {
            values: form.silence(),
            new: false,
            age: 0,
        }
    }

    /// Volumes and bands keep the loudest since the last step, so a short hit between two steps
    /// is heard; a wave keeps the newest.
    fn take(&mut self, form: HeardForm, reading: [u8; GRID_WIDTH]) {
        if self.new && form != HeardForm::Wave {
            for (value, now) in self.values.iter_mut().zip(reading) {
                *value = now.max(*value);
            }
        } else {
            self.values = reading;
        }
        self.new = true;
        self.age = 0;
    }
}

#[derive(Clone)]
pub(super) struct SoundListening {
    tap: &'static SignalTap,
    analyzer: Analyzer<EarAnalysis>,
    /// Counts the stretches of listening, so a reading of an earlier one is dropped.
    run: u64,
    ears: [Option<(Ear, Heard)>; LAYER_COUNT],
}

impl Default for SoundListening {
    /// Tests read on their own thread, so a reading is there at once.
    fn default() -> Self {
        let tap = master_signal_tap();
        #[cfg(test)]
        let analyzer = Analyzer::inline(tap);
        #[cfg(not(test))]
        let analyzer = Analyzer::worker(tap);
        Self::with_analyzer(tap, analyzer)
    }
}

impl SoundListening {
    #[cfg(test)]
    pub(super) fn new(tap: &'static SignalTap) -> Self {
        Self::with_analyzer(tap, Analyzer::inline(tap))
    }

    fn with_analyzer(tap: &'static SignalTap, analyzer: Analyzer<EarAnalysis>) -> Self {
        Self {
            tap,
            analyzer,
            run: 0,
            ears: [None; LAYER_COUNT],
        }
    }

    /// Stops listening and forgets what was heard.
    pub(super) fn rest(&mut self) {
        if self.ears.iter().any(Option::is_some) {
            self.ears = [None; LAYER_COUNT];
            self.run += 1;
            self.tap
                .select(SignalListener::Layers, SignalSet::default());
            self.tap.measure_peaks(false);
        }
    }

    /// Once per clock pulse, before the layers step: listens to what each layer `wants`, and takes
    /// the readings that are ready.
    pub(super) fn listen(&mut self, wants: [Option<(HeardForm, ListenTo)>; LAYER_COUNT]) {
        if wants.iter().all(Option::is_none) {
            self.rest();
            return;
        }
        for (ear, want) in self.ears.iter_mut().zip(wants) {
            let listening = ear.map(|(ear, _)| (ear.form, ear.listen_to));
            if listening != want {
                *ear = want.map(|(form, listen_to)| {
                    let since = listen_to
                        .signal()
                        .map_or(0, |signal| self.tap.written(signal));
                    let ear = Ear {
                        form,
                        listen_to,
                        since,
                    };
                    (ear, Heard::nothing(form))
                });
            }
        }
        for (_, heard) in self.ears.iter_mut().flatten() {
            heard.age = heard.age.saturating_add(1);
        }
        self.listen_to_volumes();
        self.listen_to_signals();
    }

    fn listen_to_volumes(&mut self) {
        let volumes = |ear: &Ear| ear.form == HeardForm::Volumes;
        let measures = self.ears.iter().flatten().any(|(ear, _)| volumes(ear));
        self.tap.measure_peaks(measures);
        if !measures {
            return;
        }
        for listen_to in ListenTo::choices(HeardForm::Volumes) {
            let peaks: [Option<f32>; GRID_WIDTH] =
                std::array::from_fn(|column| self.tap.take_peak(listen_to.volume_column(column)?));
            if peaks.iter().all(Option::is_none) {
                continue;
            }
            let levels = peaks.map(|peak| peak.map_or(0, |peak| peak_level(peak) / 2));
            for (ear, heard) in self.ears.iter_mut().flatten() {
                if volumes(ear) && ear.listen_to == listen_to {
                    heard.take(ear.form, levels);
                }
            }
        }
    }

    fn listen_to_signals(&mut self) {
        let ears = self.ears.map(|ear| ear.map(|(ear, _)| ear));
        let signals = ears
            .iter()
            .flatten()
            .fold(SignalSet::default(), |set, ear| {
                match ear.listen_to.signal() {
                    Some(signal) => set.with(signal),
                    None => set,
                }
            });
        self.tap.select(SignalListener::Layers, signals);
        if signals.is_empty() {
            return;
        }
        self.analyzer.try_submit(self.run, ears);
        let Some((read_for, readings)): Option<EarReadings> = self.analyzer.take(self.run) else {
            return;
        };
        for ((ear, read_for), reading) in self.ears.iter_mut().zip(read_for).zip(readings) {
            if let (Some((ear, heard)), Some(reading)) = (ear, reading) {
                if read_for == Some(*ear) {
                    heard.take(ear.form, reading);
                }
            }
        }
    }

    /// What layer `index` hears at the step it takes now; None for one that does not listen.
    fn hear(&mut self, index: usize) -> Option<[u8; GRID_WIDTH]> {
        let (ear, heard) = self.ears[index].as_mut()?;
        if !heard.new && heard.age >= SILENT_PULSES {
            heard.values = ear.form.silence();
        }
        heard.new = false;
        Some(heard.values)
    }
}

impl NativeRunner {
    /// Before the layers step over a clock pulse; costs nothing while no behavior listens.
    pub(super) fn listen_to_the_sound(&mut self) {
        let wants = std::array::from_fn(|index| {
            let layer = self.layers.get(index)?;
            let form = layer.engine.behavior().hears()?;
            Some((form, layer.listen_to.heard_as(form)))
        });
        self.sound_listening.listen(wants);
    }

    /// Hands layer `index`'s behavior what it hears, for the step it takes now.
    pub(super) fn hand_over_what_is_heard(&mut self, index: usize) {
        if let Some(heard) = self.sound_listening.hear(index) {
            self.layers[index].engine.set_heard(heard);
        }
    }
}

#[cfg(test)]
mod tests;
