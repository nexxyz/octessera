use super::voice_config_read::{config_number, config_string, cutoff_hz_to_display};
use super::{enum_item, group, number_item, selected_index, NativeMenuItem};
use crate::native_runner::voice_shaping_rows::{
    ShapingRow, AMP_ENV_ROWS, AMP_ROWS, FILTER_ENV_ROWS, FILTER_ROWS,
};

const FILTER_TYPES: [&str; 4] = ["lowpass", "highpass", "bandpass", "notch"];

/// The menu row of `row` under `voice_key` (`instruments.0.fm`), showing `value`.
pub(super) fn shaping_item(voice_key: &str, row: &ShapingRow, value: i32) -> NativeMenuItem {
    let [group, leaf] = row.path;
    number_item(
        row.label,
        format!("{voice_key}.{group}.{leaf}"),
        value,
        row.range.0,
        row.range.1,
        row.step,
    )
}

pub(super) fn shaping_group<'r>(
    label: &str,
    voice_key: &str,
    rows: impl IntoIterator<Item = (&'r ShapingRow, i32)>,
) -> NativeMenuItem {
    group(
        label,
        rows.into_iter()
            .map(|(row, value)| shaping_item(voice_key, row, value))
            .collect(),
    )
}

/// The Filter group: its Type row, then its number rows with `value` showing each.
pub(super) fn filter_group(
    voice_key: &str,
    filter_type: &str,
    value: impl Fn(&ShapingRow) -> i32,
) -> NativeMenuItem {
    let mut rows = vec![enum_item(
        "Type",
        format!("{voice_key}.filter.type"),
        FILTER_TYPES.to_vec(),
        selected_index(&FILTER_TYPES, filter_type),
    )];
    rows.extend(
        FILTER_ROWS
            .iter()
            .map(|row| shaping_item(voice_key, row, value(row))),
    );
    group("Filter", rows)
}

/// The menu position of `row` read from `config` at `path`, or `fallback` (Hz for Cutoff).
pub(super) fn config_row_value(
    config: &serde_json::Value,
    row: &ShapingRow,
    path: &[&str],
    fallback: i32,
) -> i32 {
    let stored = config_number(config, path, fallback);
    if row.is_cutoff() {
        cutoff_hz_to_display(stored)
    } else {
        stored
    }
}

/// Filter and Volume of a voice whose config holds them as JSON.
pub(super) fn json_filter_and_volume_groups(
    voice_key: &str,
    config: &serde_json::Value,
    cutoff_fallback_hz: i32,
) -> [NativeMenuItem; 2] {
    let value = |row: &ShapingRow| {
        let fallback = if row.is_cutoff() {
            cutoff_fallback_hz
        } else {
            row.default
        };
        config_row_value(config, row, &row.path, fallback)
    };
    [
        filter_group(
            voice_key,
            config_string(config, &["filter", "type"], "lowpass"),
            value,
        ),
        shaping_group(
            "Volume",
            voice_key,
            AMP_ROWS.iter().map(|row| (row, value(row))),
        ),
    ]
}

/// Filter, Volume, Amp Env and Filter Env of a voice whose config holds them all as JSON.
pub(super) fn json_voice_shaping_groups(
    voice_key: &str,
    config: &serde_json::Value,
    cutoff_fallback_hz: i32,
    amp_env_fallbacks: [i32; 4],
) -> [NativeMenuItem; 4] {
    let [filter, volume] = json_filter_and_volume_groups(voice_key, config, cutoff_fallback_hz);
    let value = |row: &ShapingRow| config_row_value(config, row, &row.path, row.default);
    [
        filter,
        volume,
        shaping_group(
            "Amp Env",
            voice_key,
            AMP_ENV_ROWS
                .iter()
                .zip(amp_env_fallbacks)
                .map(|(row, fallback)| (row, config_row_value(config, row, &row.path, fallback))),
        ),
        shaping_group(
            "Filter Env",
            voice_key,
            FILTER_ENV_ROWS.iter().map(|row| (row, value(row))),
        ),
    ]
}
