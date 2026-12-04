use super::modulation::target_table::FieldTag::{self, Additive, Live, Stepped};
use super::voice_param_rows::{fm_row, pluck_row};
use super::{
    cutoff_display_position_to_hz, cutoff_display_to_hz, cutoff_hz_to_display, drum_config,
    NativeInstrumentSlot, Value,
};
use crate::native_menu::{
    ENV_ATTACK_MS, ENV_DECAY_MS, ENV_RELEASE_MS, ENV_SUSTAIN_PCT, FILTER_ENV_AMOUNT_PCT,
    FILTER_KEY_TRACKING_PCT, FILTER_RESONANCE,
};
use crate::protocol::RuntimeAudioCommand;

/// One filter, amp or envelope row that every voice with that group shares: where its value
/// sits in the voice's config, its menu row, its fallback, whether a picker offers it on every
/// voice, and how a modulation target treats it.
pub(crate) struct ShapingRow {
    pub(crate) path: &'static [&'static str],
    pub(crate) label: &'static str,
    pub(crate) range: (i32, i32),
    pub(crate) step: i32,
    pub(crate) default: i32,
    pub(crate) bindable: bool,
    pub(in crate::native_runner) tag: Option<FieldTag>,
}

/// A row no modulation targets.
pub(super) const fn plain(
    path: &'static [&'static str],
    label: &'static str,
    range: (i32, i32),
    step: i32,
    default: i32,
) -> ShapingRow {
    ShapingRow {
        path,
        label,
        range,
        step,
        default,
        bindable: false,
        tag: None,
    }
}

pub(super) const fn row(
    path: &'static [&'static str],
    label: &'static str,
    range: (i32, i32),
    step: i32,
    default: i32,
    tag: FieldTag,
) -> ShapingRow {
    ShapingRow {
        tag: Some(tag),
        ..plain(path, label, range, step, default)
    }
}

pub(super) const fn bindable(row: ShapingRow) -> ShapingRow {
    ShapingRow {
        bindable: true,
        ..row
    }
}

/// Cutoff's range and fallback are menu positions and Hz: its rows sit on a log curve.
pub(crate) const FILTER_ROWS: [ShapingRow; 4] = [
    bindable(row(
        &["filter", "cutoffHz"],
        "Cutoff",
        (0, 255),
        1,
        20_000,
        Live,
    )),
    bindable(row(
        &["filter", "resonance"],
        "Res",
        FILTER_RESONANCE,
        1,
        0,
        Live,
    )),
    row(
        &["filter", "envAmountPct"],
        "Env Amount",
        FILTER_ENV_AMOUNT_PCT,
        1,
        0,
        Additive,
    ),
    row(
        &["filter", "keyTrackingPct"],
        "Key Tracking",
        FILTER_KEY_TRACKING_PCT,
        1,
        0,
        Additive,
    ),
];

/// The Sampler shows Vel Sens on its own; its Gain row has a wider range.
pub(crate) const VEL_SENS_ROW: ShapingRow = row(
    &["amp", "velocitySensitivityPct"],
    "Vel Sens",
    (0, 100),
    1,
    100,
    Additive,
);

pub(crate) const AMP_ROWS: [ShapingRow; 2] = [
    bindable(row(&["amp", "gainPct"], "Gain", (0, 100), 1, 80, Live)),
    VEL_SENS_ROW,
];

const fn env_rows(paths: &'static [[&'static str; 2]; 4]) -> [ShapingRow; 4] {
    [
        row(&paths[0], "Attack", ENV_ATTACK_MS, 5, 5, Stepped),
        row(&paths[1], "Decay", ENV_DECAY_MS, 5, 120, Stepped),
        row(&paths[2], "Sustain", ENV_SUSTAIN_PCT, 1, 70, Additive),
        row(&paths[3], "Release", ENV_RELEASE_MS, 5, 180, Stepped),
    ]
}

pub(crate) const AMP_ENV_ROWS: [ShapingRow; 4] = env_rows(&[
    ["ampEnv", "attackMs"],
    ["ampEnv", "decayMs"],
    ["ampEnv", "sustainPct"],
    ["ampEnv", "releaseMs"],
]);
pub(crate) const FILTER_ENV_ROWS: [ShapingRow; 4] = env_rows(&[
    ["filterEnv", "attackMs"],
    ["filterEnv", "decayMs"],
    ["filterEnv", "sustainPct"],
    ["filterEnv", "releaseMs"],
]);
pub(crate) const INDEX_ENV_ROWS: [ShapingRow; 4] = env_rows(&[
    ["indexEnv", "attackMs"],
    ["indexEnv", "decayMs"],
    ["indexEnv", "sustainPct"],
    ["indexEnv", "releaseMs"],
]);

/// The row at `field` (`filter.cutoffHz`) among the filter and amp rows, and the amp and
/// filter envelope rows too when the voice has them.
pub(crate) fn shaping_row(field: &str, with_envs: bool) -> Option<&'static ShapingRow> {
    let envs: &'static [ShapingRow] = match field.split_once('.') {
        Some(("ampEnv", _)) if with_envs => &AMP_ENV_ROWS,
        Some(("filterEnv", _)) if with_envs => &FILTER_ENV_ROWS,
        _ => &[],
    };
    row_in(&FILTER_ROWS, field)
        .or_else(|| row_in(&AMP_ROWS, field))
        .or_else(|| row_in(envs, field))
}

pub(crate) fn row_in(rows: &'static [ShapingRow], field: &str) -> Option<&'static ShapingRow> {
    rows.iter()
        .find(|row| row.path.iter().copied().eq(field.split('.')))
}

impl ShapingRow {
    /// The (path, min, max) the Synth's numeric field lookup answers.
    pub(crate) fn field(&'static self) -> (&'static [&'static str], i32, i32) {
        (self.path, self.range.0, self.range.1)
    }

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
