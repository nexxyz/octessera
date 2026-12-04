use super::voice_param_rows::{FM_TONE_ROWS, PLUCK_STRING_ROWS};
use super::voice_shaping_rows::{
    shaping_row, ShapingRow, AMP_ENV_ROWS, AMP_ROWS, FILTER_ENV_ROWS, FILTER_ROWS,
};
use super::*;
use crate::native_menu::{OSC_DETUNE_CENTS, OSC_LEVEL_PCT, OSC_OCTAVE, OSC_PULSE_WIDTH_PCT};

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

/// `config` with each one-level row (`decayMs`, not `ampEnv.decayMs`) set to its default.
fn with_row_defaults(rows: &[ShapingRow], mut config: Value) -> Value {
    for row in rows {
        config[row.path[0]] = json!(row.default);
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

/// The numeric oscillator rows: their menu suffix, JSON path, and range.
pub(super) const SYNTH_OSC_FIELDS: &[(&str, &[&str], (i32, i32))] = &[
    ("osc1.octave", &["osc1", "octave"], OSC_OCTAVE),
    ("osc1.levelPct", &["osc1", "levelPct"], OSC_LEVEL_PCT),
    (
        "osc1.detuneCents",
        &["osc1", "detuneCents"],
        OSC_DETUNE_CENTS,
    ),
    (
        "osc1.pulseWidthPct",
        &["osc1", "pulseWidthPct"],
        OSC_PULSE_WIDTH_PCT,
    ),
    ("osc2.octave", &["osc2", "octave"], OSC_OCTAVE),
    ("osc2.levelPct", &["osc2", "levelPct"], OSC_LEVEL_PCT),
    (
        "osc2.detuneCents",
        &["osc2", "detuneCents"],
        OSC_DETUNE_CENTS,
    ),
    (
        "osc2.pulseWidthPct",
        &["osc2", "pulseWidthPct"],
        OSC_PULSE_WIDTH_PCT,
    ),
];

/// The JSON path and range of a synth row the engine takes as a scalar param
/// (`synth.osc1.levelPct`); an octave change rebuilds the slot instead.
pub(super) fn synth_scalar_field(suffix: &str) -> Option<(&'static [&'static str], i32, i32)> {
    if suffix.ends_with(".octave") {
        return None;
    }
    synth_numeric_field(suffix)
}

/// The JSON path and range of any plain numeric synth row (`synth.osc1.octave` included).
pub(super) fn synth_numeric_field(suffix: &str) -> Option<(&'static [&'static str], i32, i32)> {
    let field = suffix.strip_prefix("synth.")?;
    SYNTH_OSC_FIELDS
        .iter()
        .find(|(name, ..)| *name == field)
        .map(|&(_, path, (min, max))| (path, min, max))
        .or_else(|| {
            shaping_row(field, true)
                .filter(|row| synth_config_only(row))
                .map(ShapingRow::field)
        })
}

/// The plain numeric synth rows: the oscillator rows, then the shaping rows only its config
/// holds. Gain also has a slot field, and Cutoff and Res their own readers.
pub(super) fn synth_numeric_fields() -> impl Iterator<Item = (&'static [&'static str], i32, i32)> {
    let shaping = FILTER_ROWS
        .iter()
        .chain(&AMP_ROWS)
        .chain(&AMP_ENV_ROWS)
        .chain(&FILTER_ENV_ROWS)
        .filter(|row| synth_config_only(row))
        .map(ShapingRow::field);
    SYNTH_OSC_FIELDS
        .iter()
        .map(|&(_, path, (min, max))| (path, min, max))
        .chain(shaping)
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
    json!({
        "osc1": { "waveform": "saw", "levelPct": 80, "octave": 0, "detuneCents": 0, "pulseWidthPct": 50 },
        "osc2": { "waveform": "square", "levelPct": 72, "octave": 0, "detuneCents": 0, "pulseWidthPct": 50 },
        "amp": { "gainPct": 80, "velocitySensitivityPct": 100 },
        "ampEnv": { "attackMs": 5, "decayMs": 120, "sustainPct": 70, "releaseMs": 180 },
        "filter": { "type": "lowpass", "cutoffHz": 8000, "resonance": 0, "envAmountPct": 0, "keyTrackingPct": 0 },
        "filterEnv": { "attackMs": 5, "decayMs": 120, "sustainPct": 70, "releaseMs": 180 }
    })
}
