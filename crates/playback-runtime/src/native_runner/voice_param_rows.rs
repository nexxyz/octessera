use super::modulation::target_table::FieldTag::{Live, Stepped};
use super::voice_shaping_rows::{
    bindable, env_rows, row, row_in, shaping_row, ShapingRow, AMP_ENV_ROWS, FILTER_ENV_ROWS,
    FILTER_ROWS, VEL_SENS_ROW,
};
use super::{set_json_path_number, NativeInstrumentSlot, Value};
use crate::native_menu::SAMPLE_GAIN_MAX_PCT;
use std::sync::Arc;

/// A Synth oscillator's number rows after its Wave choice; an Octave change rebuilds the voice.
pub(crate) const OSC1_ROWS: [ShapingRow; 4] = osc_rows(
    &[
        ["osc1", "octave"],
        ["osc1", "levelPct"],
        ["osc1", "detuneCents"],
        ["osc1", "pulseWidthPct"],
    ],
    80,
);
pub(crate) const OSC2_ROWS: [ShapingRow; 4] = osc_rows(
    &[
        ["osc2", "octave"],
        ["osc2", "levelPct"],
        ["osc2", "detuneCents"],
        ["osc2", "pulseWidthPct"],
    ],
    72,
);

const fn osc_rows(paths: &'static [[&'static str; 2]; 4], level: i32) -> [ShapingRow; 4] {
    [
        row(&paths[0], "Octave", (-2, 2), 1, 0, Stepped),
        row(&paths[1], "Level", (0, 100), 1, level, Live),
        row(&paths[2], "Detune", (-50, 50), 1, 0, Live),
        row(&paths[3], "Pulse Width", (5, 95), 1, 50, Live),
    ]
}

/// FM's Ratio choices; a Ratio change rebuilds the voice.
pub(crate) const FM_RATIOS: [&str; 8] = ["0.5", "1", "2", "3", "4", "5", "6", "8"];

/// FM's Tone rows after its Ratio choice.
pub(crate) const FM_TONE_ROWS: [ShapingRow; 5] = [
    bindable(row(&["ratioFineCents"], "Fine", (-100, 100), 1, 0, Live)),
    bindable(row(&["index"], "Index", (0, 100), 1, 50, Live)),
    bindable(row(
        &["velocityToIndexPct"],
        "Vel to Index",
        (0, 100),
        1,
        0,
        Live,
    )),
    bindable(row(&["modShapePct"], "Mod Shape", (0, 100), 1, 0, Live)),
    bindable(row(&["modMixPct"], "Mod Mix", (0, 100), 1, 0, Live)),
];

pub(crate) const PLUCK_STRING_ROWS: [ShapingRow; 7] = [
    bindable(row(&["decayMs"], "Decay", (100, 5000), 5, 1070, Live)),
    bindable(row(&["brightnessPct"], "Brightness", (0, 100), 1, 65, Live)),
    bindable(row(
        &["pickPositionPct"],
        "Pick Pos",
        (5, 50),
        1,
        25,
        Stepped,
    )),
    bindable(row(
        &["pickDepthPct"],
        "Pick Depth",
        (0, 100),
        1,
        65,
        Stepped,
    )),
    bindable(row(
        &["dispersionPct"],
        "Stiffness",
        (0, 100),
        1,
        0,
        Stepped,
    )),
    bindable(row(&["bodyAmountPct"], "Body Amt", (0, 100), 1, 0, Stepped)),
    bindable(row(
        &["bodyFrequencyHz"],
        "Body Freq",
        (100, 2000),
        1,
        500,
        Stepped,
    )),
];

/// A Drum kit voice's Edit rows after its Sound choice. Each Sound brings its own defaults
/// (`drum_voice_default`), so the rows' `0` defaults are placeholders nothing reads.
pub(crate) const DRUM_VOICE_ROWS: [ShapingRow; 8] = [
    bindable(row(&["tuneSemis"], "Tune", (-12, 12), 1, 0, Stepped)),
    bindable(row(&["decayMs"], "Decay", (20, 2000), 5, 0, Stepped)),
    bindable(row(&["tonePct"], "Tone", (0, 100), 1, 0, Stepped)),
    bindable(row(&["attackMs"], "Attack", (0, 50), 1, 0, Stepped)),
    bindable(row(&["sweepSemis"], "Sweep Pitch", (0, 36), 1, 0, Stepped)),
    bindable(row(&["sweepMs"], "Sweep Time", (0, 200), 1, 0, Stepped)),
    bindable(row(&["noiseMixPct"], "Noise", (0, 100), 1, 0, Stepped)),
    bindable(row(&["levelPct"], "Level", (0, 100), 1, 0, Stepped)),
];

pub(crate) const INDEX_ENV_ROWS: [ShapingRow; 4] = env_rows(
    &[
        ["indexEnv", "attackMs"],
        ["indexEnv", "decayMs"],
        ["indexEnv", "sustainPct"],
        ["indexEnv", "releaseMs"],
    ],
    [0, 250, 20, 120],
);

/// The Synth row at `field` (`osc1.levelPct`, `filter.cutoffHz`).
pub(crate) fn synth_row(field: &str) -> Option<&'static ShapingRow> {
    row_in(&OSC1_ROWS, field)
        .or_else(|| row_in(&OSC2_ROWS, field))
        .or_else(|| shaping_row(field, true))
}

/// The FM row at `field` (`index`, `indexEnv.decayMs`, `filter.cutoffHz`).
pub(crate) fn fm_row(field: &str) -> Option<&'static ShapingRow> {
    row_in(&FM_TONE_ROWS, field)
        .or_else(|| row_in(&INDEX_ENV_ROWS, field))
        .or_else(|| shaping_row(field, true))
}

/// The Plucked row at `field` (`decayMs`, `filter.cutoffHz`).
pub(crate) fn pluck_row(field: &str) -> Option<&'static ShapingRow> {
    row_in(&PLUCK_STRING_ROWS, field).or_else(|| shaping_row(field, true))
}

pub(crate) const SAMPLE_TUNE_ROW: ShapingRow =
    row(&["tuneSemis"], "Tune", (-24, 24), 1, 0, Stepped);
pub(crate) const SAMPLE_GAIN_ROW: ShapingRow = row(
    &["amp", "gainPct"],
    "Gain",
    (0, SAMPLE_GAIN_MAX_PCT as i32),
    1,
    100,
    Live,
);

/// A Sampler row the sample bank takes as a param: Tune, Gain and Vel Sens keep their value in a
/// slot field, the filter and envelope rows at their path in the slot's filter or envelope config.
pub(crate) struct SamplerRow {
    pub(crate) row: &'static ShapingRow,
    /// The engine takes it in whole steps, even from a modulation between steps.
    whole_steps: bool,
    field: Option<SlotField>,
}

type SlotField = (
    fn(&NativeInstrumentSlot) -> f64,
    fn(&mut NativeInstrumentSlot, i32),
);

impl SamplerRow {
    /// What the engine takes for a modulated value.
    pub(crate) fn engine_value(&self, value: f64) -> f32 {
        let value = if self.whole_steps {
            value.round()
        } else {
            value
        };
        self.row.numeric().engine_value(value)
    }

    /// The stored value; a config missing it reads the row's default, as the menu shows.
    pub(crate) fn get(&self, slot: &NativeInstrumentSlot) -> f64 {
        if let Some((get, _)) = self.field {
            return get(slot);
        }
        let (group, path) = self.row.path.split_first().unwrap_or((&"", &[]));
        let config = match *group {
            "ampEnv" => &slot.sample_amp_env,
            "filterEnv" => &slot.sample_filter_env,
            _ => &slot.sample_filter,
        };
        path.iter()
            .try_fold(config.as_ref(), |value, key| value.get(*key))
            .and_then(Value::as_f64)
            .unwrap_or(f64::from(self.row.default))
    }

    pub(crate) fn set(&self, slot: &mut NativeInstrumentSlot, value: i32) {
        if let Some((_, set)) = self.field {
            return set(slot, value);
        }
        let (group, path) = self.row.path.split_first().unwrap_or((&"", &[]));
        let config = match *group {
            "ampEnv" => Arc::make_mut(&mut slot.sample_amp_env),
            "filterEnv" => Arc::make_mut(&mut slot.sample_filter_env),
            _ => Arc::make_mut(&mut slot.sample_filter),
        };
        set_json_path_number(config, path, f64::from(value));
    }
}

const fn config_row(row: &'static ShapingRow) -> SamplerRow {
    SamplerRow {
        row,
        whole_steps: false,
        field: None,
    }
}

const SAMPLER_ROWS: [SamplerRow; 15] = [
    SamplerRow {
        row: &SAMPLE_TUNE_ROW,
        whole_steps: true,
        field: Some((
            |slot| f64::from(slot.sample_tune_semis),
            |slot, value| slot.sample_tune_semis = value as i8,
        )),
    },
    SamplerRow {
        row: &SAMPLE_GAIN_ROW,
        whole_steps: false,
        field: Some((
            |slot| f64::from(slot.sample_gain_pct),
            |slot, value| slot.sample_gain_pct = value as u16,
        )),
    },
    SamplerRow {
        row: &VEL_SENS_ROW,
        whole_steps: false,
        field: Some((
            |slot| f64::from(slot.sample_amp_velocity_sensitivity_pct),
            |slot, value| slot.sample_amp_velocity_sensitivity_pct = value as u8,
        )),
    },
    config_row(&FILTER_ROWS[0]),
    config_row(&FILTER_ROWS[1]),
    config_row(&FILTER_ROWS[2]),
    config_row(&FILTER_ROWS[3]),
    config_row(&AMP_ENV_ROWS[0]),
    config_row(&AMP_ENV_ROWS[1]),
    config_row(&AMP_ENV_ROWS[2]),
    config_row(&AMP_ENV_ROWS[3]),
    config_row(&FILTER_ENV_ROWS[0]),
    config_row(&FILTER_ENV_ROWS[1]),
    config_row(&FILTER_ENV_ROWS[2]),
    config_row(&FILTER_ENV_ROWS[3]),
];

/// The Sampler's sample bank row at `field` (`sample.tuneSemis`, `sample.filter.cutoffHz`).
pub(crate) fn sampler_row(field: &str) -> Option<&'static SamplerRow> {
    let field = field.strip_prefix("sample.")?;
    SAMPLER_ROWS.iter().find(|row| row.row.is_at(field))
}
