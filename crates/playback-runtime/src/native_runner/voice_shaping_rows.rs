use super::modulation::target_table::FieldTag::{self, Additive, Live, Stepped};
use crate::native_menu::{
    ENV_ATTACK_MS, ENV_DECAY_MS, ENV_RELEASE_MS, ENV_SUSTAIN_PCT, FILTER_ENV_AMOUNT_PCT,
    FILTER_KEY_TRACKING_PCT, FILTER_RESONANCE,
};

/// One filter, amp or envelope row that every voice with that group shares: where its value
/// sits in the voice's config, its menu row, its fallback, whether a picker offers it on every
/// voice, and how a modulation target treats it.
pub(crate) struct ShapingRow {
    pub(crate) path: &'static [&'static str],
    pub(crate) label: &'static str,
    pub(crate) range: (i32, i32),
    pub(crate) step: i32,
    pub(crate) default: i32,
    /// Read for FM, Plucked and Drum kit rows; Synth and Sampler rows follow the picker's own rules.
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

pub(super) const fn env_rows(paths: &'static [[&'static str; 2]; 4]) -> [ShapingRow; 4] {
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
    rows.iter().find(|row| row.is_at(field))
}

impl ShapingRow {
    /// Whether the row sits at `field` (`filter.cutoffHz`), compared in place on the modulation
    /// path rather than split into segments.
    pub(crate) fn is_at(&self, field: &str) -> bool {
        let rest = self.path.split_first().and_then(|(first, rest)| {
            rest.iter()
                .try_fold(field.strip_prefix(first)?, |field, key| {
                    field.strip_prefix('.')?.strip_prefix(key)
                })
        });
        rest == Some("")
    }
}
