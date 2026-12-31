//! Lets layers listen to the instrument's own sound. A behavior asks for a form of it, the layer's
//! Listen To picks whose sound it is, and at each of its steps the layer gets the newest reading;
//! nothing here waits for one.

mod analysis;
mod listen_to;
mod listen_to_row;
#[cfg(test)]
mod scripted;

use super::sound_analysis::{peak_level, Analyzer};
use super::NativeRunner;
use analysis::{Block, Blocks, EarAnalysis, EarReadings, BLOCK};
pub(super) use listen_to::ListenTo;
pub(super) use listen_to_row::{listen_to_key, parse_listen_to_key};
use platform_core::{HeardForm, GRID_WIDTH, LAYER_COUNT};
use realtime_engine::synth::{SignalListener, SignalSet, SignalTap};

/// What one layer listens to: in which form and to whom. The counts are samples of its signal.
#[derive(Clone, Copy, Debug)]
struct Ear {
    form: HeardForm,
    listen_to: ListenTo,
    /// Where it began to listen.
    since: u64,
    /// Where the last block it asked for ended.
    asked: u64,
    /// How far the signal had come at the last clock pulse.
    written: u64,
}

impl Ear {
    fn new((form, listen_to): (HeardForm, ListenTo), tap: &SignalTap) -> Self {
        let since = listen_to.signal().map_or(0, |signal| tap.written(signal));
        Self {
            form,
            listen_to,
            since,
            asked: since,
            written: since,
        }
    }

    /// The newest whole block, unless it asked for that one already or listens since later. Blocks
    /// end at multiples of their length, the same for every layer.
    fn due_block(&self) -> Option<Block> {
        let end = self.written / BLOCK * BLOCK;
        (end > self.asked && end - BLOCK >= self.since).then_some(Block {
            form: self.form,
            listen_to: self.listen_to,
            end,
        })
    }

    fn takes(&self, block: &Block) -> bool {
        (self.form, self.listen_to) == (block.form, block.listen_to)
            && block.end - BLOCK >= self.since
    }
}

/// A signal that brings nothing new for this many clock pulses is silent.
const SILENT_PULSES: u8 = 6;

/// What a layer heard.
#[derive(Clone, Copy, Default)]
struct Heard {
    /// The loudest since the layer's last step; None when nothing new came.
    loudest: Option<[u8; GRID_WIDTH]>,
    newest: Option<[u8; GRID_WIDTH]>,
    /// The clock pulses since the sound last went on.
    age: u8,
}

impl Heard {
    fn take(&mut self, values: [u8; GRID_WIDTH]) {
        let loudest = self.loudest.unwrap_or_default();
        self.loudest = Some(std::array::from_fn(|x| loudest[x].max(values[x])));
        self.newest = Some(values);
        self.age = 0;
    }

    /// The newest reading; None once nothing new sounds.
    fn still_sounding(&self) -> Option<[u8; GRID_WIDTH]> {
        self.newest.filter(|_| self.age < SILENT_PULSES)
    }
}

#[derive(Clone)]
pub(super) struct SoundListening {
    tap: &'static SignalTap,
    analyzer: Analyzer<EarAnalysis>,
    /// Counts the stretches of listening, so a reading of an earlier one is dropped.
    run: u64,
    /// Each layer's, and none at all while no layer listens.
    ears: Vec<Option<Ear>>,
    heard: [Heard; LAYER_COUNT],
    #[cfg(test)]
    script: Option<scripted::Script>,
}

impl Default for SoundListening {
    /// The first runner starts the worker, before anything plays, and every later one shares it, so
    /// no clock pulse, pick or patch load ever starts a thread.
    #[cfg(not(test))]
    fn default() -> Self {
        static EARS: std::sync::OnceLock<Analyzer<EarAnalysis>> = std::sync::OnceLock::new();
        let tap = realtime_engine::synth::master_signal_tap();
        Self::with_analyzer(tap, EARS.get_or_init(|| Analyzer::started(tap)).clone())
    }

    /// Tests hear silence, not what another test's engine plays into the process's tap, and read on
    /// their own thread, so a reading is there at once.
    #[cfg(test)]
    fn default() -> Self {
        static SILENCE: SignalTap = SignalTap::new();
        Self::new(&SILENCE)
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
            ears: Vec::new(),
            heard: [Heard::default(); LAYER_COUNT],
            #[cfg(test)]
            script: None,
        }
    }

    /// Stops listening and forgets what was heard.
    pub(super) fn rest(&mut self) {
        if !self.ears.is_empty() {
            self.ears.clear();
            self.run += 1;
            self.tap
                .select(SignalListener::Layers, SignalSet::default());
            self.tap.measure_peaks(false);
        }
    }

    /// Once per clock pulse, before the layers step: listens to what each layer `wants`, and takes
    /// the readings that are ready.
    pub(super) fn listen(&mut self, wants: [Option<(HeardForm, ListenTo)>; LAYER_COUNT]) {
        #[cfg(test)]
        self.play_the_script();
        if wants.iter().all(Option::is_none) {
            self.rest();
            return;
        }
        self.ears.resize(LAYER_COUNT, None);
        for ((ear, heard), want) in self.ears.iter_mut().zip(&mut self.heard).zip(wants) {
            if ear.map(|ear| (ear.form, ear.listen_to)) != want {
                *ear = want.map(|want| Ear::new(want, self.tap));
                *heard = Heard::default();
            }
            heard.age = heard.age.saturating_add(1);
        }
        self.listen_to_volumes();
        self.listen_to_signals();
    }

    fn listen_to_volumes(&mut self) {
        let volumes = |ear: &Ear| ear.form == HeardForm::Volumes;
        let measures = self.ears.iter().flatten().any(volumes);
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
            for (ear, heard) in self.ears.iter().zip(&mut self.heard) {
                if ear.is_some_and(|ear| volumes(&ear) && ear.listen_to == listen_to) {
                    heard.take(levels);
                }
            }
        }
    }

    /// Has each new block of sound analyzed once. A clock pulse that brings no whole block starts
    /// nothing.
    fn listen_to_signals(&mut self) {
        let readings: EarReadings = self.analyzer.take(self.run).unwrap_or_default();
        for ((ear, heard), reading) in self.ears.iter().zip(&mut self.heard).zip(readings) {
            if let (Some(ear), Some((block, values))) = (ear, reading) {
                if ear.takes(&block) {
                    heard.take(values);
                }
            }
        }
        let mut signals = SignalSet::default();
        let mut due: Blocks = [None; LAYER_COUNT];
        for (index, ear) in self.ears.iter_mut().enumerate() {
            let Some(ear) = ear else { continue };
            let Some(signal) = ear.listen_to.signal() else {
                continue;
            };
            signals = signals.with(signal);
            let written = self.tap.written(signal);
            if written > ear.written {
                ear.written = written;
                self.heard[index].age = 0;
            }
            due[index] = ear.due_block();
        }
        self.tap.select(SignalListener::Layers, signals);
        if due.iter().any(Option::is_some) && self.analyzer.try_submit(self.run, due) {
            for (ear, block) in self.ears.iter_mut().zip(due) {
                if let (Some(ear), Some(block)) = (ear, block) {
                    ear.asked = block.end;
                }
            }
        }
    }

    /// What layer `index` hears at the step it takes now; None for one that does not listen.
    fn hear(&mut self, index: usize) -> Option<[u8; GRID_WIDTH]> {
        let form = self.ears.get(index)?.as_ref()?.form;
        let heard = &mut self.heard[index];
        let loudest = heard.loudest.take().filter(|_| form != HeardForm::Wave);
        Some(
            loudest
                .or_else(|| heard.still_sounding())
                .unwrap_or(form.silence()),
        )
    }

    /// Layer `index` stands still, so its next step has no use for what sounded until now.
    fn stand_still(&mut self, index: usize) {
        let heard = &mut self.heard[index];
        heard.loudest = heard.still_sounding();
    }
}

impl NativeRunner {
    /// Before the layers step over a clock pulse; asks no layer anything while none listens.
    pub(super) fn listen_to_the_sound(&mut self) {
        if self.listen_to == [ListenTo::Off; LAYER_COUNT] {
            self.sound_listening.rest();
            return;
        }
        let wants = std::array::from_fn(|index| {
            let form = self.layers.get(index)?.engine.behavior().hears()?;
            let listen_to = self.listen_to[index].heard_as(form);
            (listen_to != ListenTo::Off).then_some((form, listen_to))
        });
        self.sound_listening.listen(wants);
        for (index, clocks) in self.transport.layer_clocks.iter().enumerate() {
            if clocks.behavior.paused {
                self.sound_listening.stand_still(index);
            }
        }
    }

    /// Hands layer `index`'s behavior what it hears, for the step it takes now. A layer
    /// that listens to nothing, and a song at rest stepped by hand, hear silence.
    pub(super) fn hand_over_what_is_heard(&mut self, index: usize) {
        let Some(form) = self.layers[index].engine.behavior().hears() else {
            return;
        };
        let heard = self.sound_listening.hear(index);
        self.layers[index]
            .engine
            .set_heard(heard.unwrap_or(form.silence()));
    }
}

#[cfg(test)]
mod behavior_tests;
#[cfg(test)]
mod tests;
