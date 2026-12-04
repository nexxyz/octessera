use super::super::voice_config_read::{config_number, config_string, cutoff_hz_to_display};
use super::super::voice_shaping_groups::{filter_group, shaping_group};
use super::{
    enum_item, factory_load_group, factory_preset_choices, group, number_item, selected_index,
    InstrumentMenuConfig, NativeMenuItem,
};
use crate::native_menu::FactoryLoadKind;
use crate::native_menu::{OSC_DETUNE_CENTS, OSC_LEVEL_PCT, OSC_OCTAVE, OSC_PULSE_WIDTH_PCT};
use crate::native_runner::voice_shaping_rows::{
    ShapingRow, AMP_ENV_ROWS, AMP_ROWS, FILTER_ENV_ROWS,
};
use crate::native_runner::{synth_filter_cutoff, synth_filter_resonance};

pub(super) fn synth_group(config: &InstrumentMenuConfig<'_>, prefix: &str) -> NativeMenuItem {
    let voice_key = format!("{prefix}.synth");
    let value = |row: &ShapingRow| match row.path {
        ["amp", "gainPct"] => i32::from(config.slot.synth_gain_pct),
        ["filter", "cutoffHz"] => cutoff_hz_to_display(i32::from(synth_filter_cutoff(config.slot))),
        ["filter", "resonance"] => i32::from(synth_filter_resonance(config.slot)),
        path => config_number(&config.slot.synth_config, &path, row.default),
    };
    let rows = |rows: &'static [ShapingRow]| rows.iter().map(move |row| (row, value(row)));
    group(
        "Synth",
        vec![
            factory_load_group(
                FactoryLoadKind::SynthPreset,
                config.index,
                "Preset",
                factory_preset_choices("synth"),
            ),
            oscillator_group(
                config,
                prefix,
                "Osc 1",
                "osc1",
                config_string(&config.slot.synth_config, &["osc1", "waveform"], "saw"),
                80,
            ),
            oscillator_group(
                config,
                prefix,
                "Osc 2",
                "osc2",
                config_string(&config.slot.synth_config, &["osc2", "waveform"], "square"),
                72,
            ),
            filter_group(
                &voice_key,
                config_string(&config.slot.synth_config, &["filter", "type"], "lowpass"),
                value,
            ),
            shaping_group("Volume", &voice_key, rows(&AMP_ROWS)),
            shaping_group("Amp Env", &voice_key, rows(&AMP_ENV_ROWS)),
            shaping_group("Filter Env", &voice_key, rows(&FILTER_ENV_ROWS)),
        ],
    )
}

fn oscillator_group(
    config: &InstrumentMenuConfig<'_>,
    prefix: &str,
    label: &str,
    osc: &str,
    waveform: &str,
    default_level: i32,
) -> NativeMenuItem {
    group(
        label,
        vec![
            enum_item(
                "Wave",
                format!("{prefix}.synth.{osc}.waveform"),
                vec!["sine", "triangle", "saw", "square", "pulse"],
                selected_index(&["sine", "triangle", "saw", "square", "pulse"], waveform),
            ),
            number_item(
                "Octave",
                format!("{prefix}.synth.{osc}.octave"),
                config_number(&config.slot.synth_config, &[osc, "octave"], 0),
                OSC_OCTAVE.0,
                OSC_OCTAVE.1,
                1,
            ),
            number_item(
                "Level",
                format!("{prefix}.synth.{osc}.levelPct"),
                config_number(&config.slot.synth_config, &[osc, "levelPct"], default_level),
                OSC_LEVEL_PCT.0,
                OSC_LEVEL_PCT.1,
                1,
            ),
            number_item(
                "Detune",
                format!("{prefix}.synth.{osc}.detuneCents"),
                config_number(&config.slot.synth_config, &[osc, "detuneCents"], 0),
                OSC_DETUNE_CENTS.0,
                OSC_DETUNE_CENTS.1,
                1,
            ),
            number_item(
                "Pulse Width",
                format!("{prefix}.synth.{osc}.pulseWidthPct"),
                config_number(&config.slot.synth_config, &[osc, "pulseWidthPct"], 50),
                OSC_PULSE_WIDTH_PCT.0,
                OSC_PULSE_WIDTH_PCT.1,
                1,
            ),
        ],
    )
}
