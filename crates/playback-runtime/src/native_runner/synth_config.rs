use super::voice_param_rows::{synth_row, FM_TONE_ROWS, OSC1_ROWS, OSC2_ROWS, PLUCK_STRING_ROWS};
use super::voice_shaping_rows::{ShapingRow, AMP_ENV_ROWS, AMP_ROWS, FILTER_ENV_ROWS, FILTER_ROWS};
use super::*;

pub(super) fn pluck_default_config() -> Value {
    let synth = synth_default_config();
    with_row_defaults(
        &PLUCK_STRING_ROWS,
        json!({
            "amp": { "gainPct": 80, "velocitySensitivityPct": 100 },
            "ampEnv": { "attackMs": 0, "decayMs": 300, "sustainPct": 100, "releaseMs": 900 },
            "filter": synth["filter"],
            "filterEnv": synth["filterEnv"]
        }),
    )
}

pub(super) fn fm_default_config() -> Value {
    let synth = synth_default_config();
    with_row_defaults(
        &FM_TONE_ROWS,
        json!({
            "ratio": "2",
            "indexEnv": { "attackMs": 0, "decayMs": 250, "sustainPct": 20, "releaseMs": 120 },
            "amp": { "gainPct": 80, "velocitySensitivityPct": 100 },
            "ampEnv": { "attackMs": 5, "decayMs": 300, "sustainPct": 70, "releaseMs": 350 },
            "filter": {
                "type": "lowpass",
                "cutoffHz": 20_000,
                "resonance": 0,
                "envAmountPct": 0,
                "keyTrackingPct": 0
            },
            "filterEnv": synth["filterEnv"]
        }),
    )
}

/// `config` with each row set to its default.
fn with_row_defaults<'r>(
    rows: impl IntoIterator<Item = &'r ShapingRow>,
    mut config: Value,
) -> Value {
    for row in rows {
        let node = row
            .path
            .iter()
            .fold(&mut config, |node, key| &mut node[*key]);
        *node = json!(row.default);
    }
    config
}

pub(crate) fn synth_filter_resonance(instrument: &NativeInstrumentSlot) -> u8 {
    instrument
        .synth_config
        .get("filter")
        .and_then(|filter| filter.get("resonance"))
        .and_then(Value::as_u64)
        .unwrap_or(20)
        .min(255) as u8
}

pub(crate) fn synth_filter_cutoff(instrument: &NativeInstrumentSlot) -> u16 {
    instrument
        .synth_config
        .get("filter")
        .and_then(|filter| filter.get("cutoffHz"))
        .and_then(Value::as_u64)
        .unwrap_or(8000)
        .clamp(20, 20000) as u16
}

pub(super) fn synth_i32_at(instrument: &NativeInstrumentSlot, path: &[&str], fallback: i32) -> i32 {
    value_i32_at(&instrument.synth_config, path, fallback)
}

pub(super) fn synth_string_at(
    instrument: &NativeInstrumentSlot,
    path: &[&str],
    fallback: &str,
) -> String {
    value_string_at(&instrument.synth_config, path, fallback)
}

/// The synth row the engine takes as a scalar param (`synth.osc1.levelPct`); an octave change
/// rebuilds the slot instead.
pub(super) fn synth_scalar_field(suffix: &str) -> Option<&'static ShapingRow> {
    if suffix.ends_with(".octave") {
        return None;
    }
    synth_numeric_field(suffix)
}

/// Any plain numeric synth row (`synth.osc1.octave` included).
pub(super) fn synth_numeric_field(suffix: &str) -> Option<&'static ShapingRow> {
    synth_row(suffix.strip_prefix("synth.")?).filter(|row| synth_config_only(row))
}

/// The plain numeric synth rows: the oscillator rows, then the shaping rows only its config
/// holds. Gain also has a slot field, and Cutoff and Res their own readers.
pub(super) fn synth_numeric_fields() -> impl Iterator<Item = &'static ShapingRow> {
    OSC1_ROWS
        .iter()
        .chain(&OSC2_ROWS)
        .chain(&FILTER_ROWS)
        .chain(&AMP_ROWS)
        .chain(&AMP_ENV_ROWS)
        .chain(&FILTER_ENV_ROWS)
        .filter(|row| synth_config_only(row))
}

fn synth_config_only(row: &ShapingRow) -> bool {
    !matches!(
        row.path,
        ["amp", "gainPct"] | ["filter", "cutoffHz" | "resonance"]
    )
}

pub(super) fn cutoff_display_to_hz(display: i32) -> i32 {
    cutoff_display_position_to_hz(f64::from(display)).round() as i32
}

/// The cutoff at a display position that may sit between two menu steps, on the same log curve.
pub(super) fn cutoff_display_position_to_hz(display: f64) -> f64 {
    let t = display.clamp(0.0, 255.0) / 255.0;
    20.0 * (20_000.0_f64 / 20.0).ln().mul_add(t, 0.0).exp()
}

pub(crate) fn cutoff_hz_to_display(hz: i32) -> i32 {
    let h = hz.clamp(20, 20_000) as f64;
    ((h / 20.0).ln() / (20_000.0_f64 / 20.0).ln() * 255.0).round() as i32
}

pub(super) fn synth_default_config() -> Value {
    with_row_defaults(
        OSC1_ROWS.iter().chain(&OSC2_ROWS),
        json!({
            "osc1": { "waveform": "saw" },
            "osc2": { "waveform": "square" },
            "amp": { "gainPct": 80, "velocitySensitivityPct": 100 },
            "ampEnv": { "attackMs": 5, "decayMs": 120, "sustainPct": 70, "releaseMs": 180 },
            "filter": { "type": "lowpass", "cutoffHz": 8000, "resonance": 0, "envAmountPct": 0, "keyTrackingPct": 0 },
            "filterEnv": { "attackMs": 5, "decayMs": 120, "sustainPct": 70, "releaseMs": 180 }
        }),
    )
}
