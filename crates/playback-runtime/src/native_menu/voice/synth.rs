use super::super::voice_config_read::{config_number, config_string};
use super::super::voice_shaping_groups::{filter_group, shaping_group, shaping_item};
use super::{
    enum_item, factory_load_group, factory_preset_choices, group, selected_index,
    InstrumentMenuConfig, NativeMenuItem,
};
use crate::native_menu::FactoryLoadKind;
use crate::native_runner::voice_param_rows::{OSC1_ROWS, OSC2_ROWS};
use crate::native_runner::voice_shaping_rows::{
    ShapingRow, AMP_ENV_ROWS, AMP_ROWS, FILTER_ENV_ROWS,
};
use crate::native_runner::{cutoff_hz_to_display, synth_filter_cutoff, synth_filter_resonance};

pub(super) fn synth_group(config: &InstrumentMenuConfig<'_>, prefix: &str) -> NativeMenuItem {
    let voice_key = format!("{prefix}.synth");
    let value = |row: &ShapingRow| match row.path {
        ["amp", "gainPct"] => i32::from(config.slot.synth_gain_pct),
        ["filter", "cutoffHz"] => cutoff_hz_to_display(i32::from(synth_filter_cutoff(config.slot))),
        ["filter", "resonance"] => i32::from(synth_filter_resonance(config.slot)),
        path => config_number(&config.slot.synth_config, path, row.default),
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
                &voice_key,
                "Osc 1",
                "osc1",
                config_string(&config.slot.synth_config, &["osc1", "waveform"], "saw"),
                &OSC1_ROWS,
            ),
            oscillator_group(
                config,
                &voice_key,
                "Osc 2",
                "osc2",
                config_string(&config.slot.synth_config, &["osc2", "waveform"], "square"),
                &OSC2_ROWS,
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
    voice_key: &str,
    label: &str,
    osc: &str,
    waveform: &str,
    rows: &'static [ShapingRow],
) -> NativeMenuItem {
    let synth = &config.slot.synth_config;
    let wave = enum_item(
        "Wave",
        format!("{voice_key}.{osc}.waveform"),
        vec!["sine", "triangle", "saw", "square", "pulse"],
        selected_index(&["sine", "triangle", "saw", "square", "pulse"], waveform),
    );
    let numbers = rows
        .iter()
        .map(|row| shaping_item(voice_key, row, config_number(synth, row.path, row.default)));
    group(label, [wave].into_iter().chain(numbers).collect())
}
