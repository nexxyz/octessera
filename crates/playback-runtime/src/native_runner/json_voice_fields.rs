use super::voice_param_rows::{fm_row, pluck_row};
use super::voice_shaping_rows::ShapingRow;
use super::{
    cutoff_display_position_to_hz, cutoff_display_to_hz, cutoff_hz_to_display, drum_config,
    NativeInstrumentSlot, Value,
};
use crate::protocol::RuntimeAudioCommand;

impl ShapingRow {
    pub(crate) fn numeric(&'static self) -> NumericField {
        NumericField {
            path: self.path,
            range: self.range,
        }
    }
}

/// A numeric voice row: where its config stores it and its menu range. Cutoff sits on a log
/// curve; every other row stores its menu value.
#[derive(Clone, Copy)]
pub(crate) struct NumericField {
    pub(crate) path: &'static [&'static str],
    pub(crate) range: (i32, i32),
}

impl From<(&'static [&'static str], i32, i32)> for NumericField {
    fn from((path, min, max): (&'static [&'static str], i32, i32)) -> Self {
        Self {
            path,
            range: (min, max),
        }
    }
}

impl NumericField {
    pub(crate) fn is_cutoff(self) -> bool {
        self.path == ["filter", "cutoffHz"]
    }

    pub(crate) fn clamp(self, value: i32) -> i32 {
        value.clamp(self.range.0, self.range.1)
    }

    /// What the config stores for a menu value.
    pub(crate) fn stored(self, menu_value: i32) -> i32 {
        if self.is_cutoff() {
            cutoff_display_to_hz(menu_value)
        } else {
            menu_value
        }
    }

    /// The menu value of a stored value.
    pub(crate) fn menu_value(self, stored: i32) -> i32 {
        if self.is_cutoff() {
            cutoff_hz_to_display(stored)
        } else {
            stored
        }
    }

    /// What the config stores for a binding value: whole menu steps.
    pub(crate) fn binding_stored(self, value: f64) -> i32 {
        self.stored(
            value
                .round()
                .clamp(f64::from(self.range.0), f64::from(self.range.1)) as i32,
        )
    }

    /// What the engine takes for a modulated value: between menu steps, so a slow LFO glides.
    pub(crate) fn engine_value(self, value: f64) -> f32 {
        if self.is_cutoff() {
            cutoff_display_position_to_hz(value) as f32
        } else {
            value.clamp(f64::from(self.range.0), f64::from(self.range.1)) as f32
        }
    }
}

/// A voice that keeps every numeric row in its JSON config and takes live changes as path
/// params: FM, Plucked, and a Drum kit's shared rows.
#[derive(Clone, Copy)]
pub(crate) enum JsonVoice {
    Fm,
    Pluck,
    Drum,
}

impl JsonVoice {
    /// The voice and row of an instrument field (`fm.filter.cutoffHz`); none for a Drum kit's
    /// per-voice rows.
    pub(crate) fn numeric_field(field: &str) -> Option<(Self, NumericField)> {
        if let Some(rest) = field.strip_prefix("fm.") {
            Some((Self::Fm, fm_row(rest)?.numeric()))
        } else if let Some(rest) = field.strip_prefix("pluck.") {
            Some((Self::Pluck, pluck_row(rest)?.numeric()))
        } else if field.starts_with("drum.") {
            Some((Self::Drum, drum_config::common_numeric_field(field)?))
        } else {
            None
        }
    }

    pub(crate) fn config(self, instrument: &NativeInstrumentSlot) -> &Value {
        match self {
            Self::Fm => &instrument.fm_config,
            Self::Pluck => &instrument.pluck_config,
            Self::Drum => &instrument.drum_config,
        }
    }

    pub(crate) fn config_mut(self, instrument: &mut NativeInstrumentSlot) -> &mut Value {
        match self {
            Self::Fm => &mut instrument.fm_config,
            Self::Pluck => &mut instrument.pluck_config,
            Self::Drum => &mut instrument.drum_config,
        }
    }

    /// The engine command setting `field` (`fm.index`) of slot `index`.
    pub(crate) fn command(self, index: usize, field: &str, value: f32) -> RuntimeAudioCommand {
        let path = field.into();
        match self {
            Self::Fm => RuntimeAudioCommand::SetFmParam {
                instrument_slot: index,
                generation: 0,
                path,
                value,
            },
            Self::Pluck => RuntimeAudioCommand::SetPluckParam {
                instrument_slot: index,
                generation: 0,
                path,
                value,
            },
            Self::Drum => RuntimeAudioCommand::SetDrumParam {
                instrument_slot: index,
                voice: 0,
                generation: 0,
                path,
                value,
            },
        }
    }
}
