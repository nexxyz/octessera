use super::modulation::target_table::FieldTag::{Live, Stepped};
use super::voice_shaping_rows::{bindable, env_rows, plain, row, row_in, shaping_row, ShapingRow};

/// FM's Tone rows after its Ratio choice.
pub(crate) const FM_TONE_ROWS: [ShapingRow; 5] = [
    plain(&["ratioFineCents"], "Fine", (-100, 100), 1, 0),
    bindable(row(&["index"], "Index", (0, 100), 1, 50, Live)),
    plain(&["velocityToIndexPct"], "Vel to Index", (0, 100), 1, 0),
    plain(&["modShapePct"], "Mod Shape", (0, 100), 1, 0),
    plain(&["modMixPct"], "Mod Mix", (0, 100), 1, 0),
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
    plain(&["pickDepthPct"], "Pick Depth", (0, 100), 1, 65),
    plain(&["dispersionPct"], "Stiffness", (0, 100), 1, 0),
    plain(&["bodyAmountPct"], "Body Amt", (0, 100), 1, 0),
    plain(&["bodyFrequencyHz"], "Body Freq", (100, 2000), 1, 500),
];

pub(crate) const INDEX_ENV_ROWS: [ShapingRow; 4] = env_rows(&[
    ["indexEnv", "attackMs"],
    ["indexEnv", "decayMs"],
    ["indexEnv", "sustainPct"],
    ["indexEnv", "releaseMs"],
]);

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
