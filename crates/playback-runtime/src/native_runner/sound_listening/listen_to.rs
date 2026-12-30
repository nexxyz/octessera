use platform_core::{HeardForm, NativeBehavior, BUS_COUNT, INSTRUMENT_COUNT};
use realtime_engine::synth::SignalSource;

/// What a layer whose behavior listens to the sound listens to, its Listen To row.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(in crate::native_runner) enum ListenTo {
    /// Nothing: the behavior hears silence.
    #[default]
    Off,
    Master,
    Instrument(usize),
    Bus(usize),
    /// The volume of every instrument.
    Instruments,
    /// The volume of every FX bus and the master.
    Buses,
}

impl ListenTo {
    /// Every choice, the ones a behavior hearing `form` offers.
    pub(in crate::native_runner) fn choices(form: HeardForm) -> Vec<Self> {
        match form {
            HeardForm::Volumes => vec![Self::Off, Self::Instruments, Self::Buses],
            HeardForm::Bands | HeardForm::Wave => [Self::Off, Self::Master]
                .into_iter()
                .chain((0..INSTRUMENT_COUNT).map(Self::Instrument))
                .chain((0..BUS_COUNT).map(Self::Bus))
                .collect(),
        }
    }

    pub(super) fn offered_to(self, form: HeardForm) -> bool {
        match self {
            Self::Off => true,
            Self::Instruments | Self::Buses => form == HeardForm::Volumes,
            Self::Master | Self::Instrument(_) | Self::Bus(_) => form != HeardForm::Volumes,
        }
    }

    /// What a layer listens to when it picks `behavior`.
    pub(in crate::native_runner) fn start_of(behavior: NativeBehavior) -> Self {
        Self::start(behavior.hears(), behavior.listens_from_start())
    }

    pub(super) fn start(form: Option<HeardForm>, listens: bool) -> Self {
        match form.filter(|_| listens) {
            None => Self::Off,
            Some(HeardForm::Volumes) => Self::Instruments,
            Some(HeardForm::Bands | HeardForm::Wave) => Self::Master,
        }
    }

    pub(in crate::native_runner) fn wire_name(self) -> String {
        match self {
            Self::Off => "off".into(),
            Self::Master => "master".into(),
            Self::Instrument(index) => format!("I{}", index + 1),
            Self::Bus(index) => format!("B{}", index + 1),
            Self::Instruments => "instruments".into(),
            Self::Buses => "buses".into(),
        }
    }

    pub(in crate::native_runner) fn from_wire(name: &str) -> Option<Self> {
        [HeardForm::Volumes, HeardForm::Bands]
            .into_iter()
            .flat_map(Self::choices)
            .find(|choice| choice.wire_name() == name)
    }

    /// This choice as a behavior hearing `form` takes it: one it does not offer reads as Off.
    pub(in crate::native_runner) fn heard_as(self, form: HeardForm) -> Self {
        if self.offered_to(form) {
            self
        } else {
            Self::Off
        }
    }

    /// The one signal it listens to; None for the volumes of several and for Off.
    pub(super) fn signal(self) -> Option<SignalSource> {
        match self {
            Self::Master => Some(SignalSource::Master),
            Self::Instrument(index) => Some(SignalSource::Instrument(index)),
            Self::Bus(index) => Some(SignalSource::Bus(index)),
            Self::Off | Self::Instruments | Self::Buses => None,
        }
    }

    /// The source whose volume grid column `column` shows, as the Mix page lays them out: the
    /// master stands sixth.
    pub(super) fn volume_column(self, column: usize) -> Option<SignalSource> {
        match self {
            Self::Instruments => Some(SignalSource::Instrument(column)),
            Self::Buses if column < BUS_COUNT => Some(SignalSource::Bus(column)),
            Self::Buses if column == BUS_COUNT + 1 => Some(SignalSource::Master),
            _ => None,
        }
    }
}
