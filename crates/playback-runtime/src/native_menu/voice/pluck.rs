use super::super::voice_config_read::{config_number, cutoff_hz_to_display};
use super::{
    enum_item, factory_load_group, factory_preset_choices, group, number_item, selected_index,
    InstrumentMenuConfig, NativeMenuItem,
};
use crate::native_menu::FactoryLoadKind;
use crate::native_menu::{
    ENV_ATTACK_MS, ENV_DECAY_MS, ENV_RELEASE_MS, ENV_SUSTAIN_PCT, FILTER_ENV_AMOUNT_PCT,
    FILTER_KEY_TRACKING_PCT, FILTER_RESONANCE,
};

pub(super) fn pluck_group(config: &InstrumentMenuConfig<'_>, prefix: &str) -> NativeMenuItem {
    let pluck = &config.slot.pluck_config;
    group(
        "Plucked",
        vec![
            factory_load_group(
                FactoryLoadKind::PluckPreset,
                config.index,
                "Preset",
                factory_preset_choices("pluck"),
            ),
            group(
                "String",
                vec![
                    number_item(
                        "Decay",
                        format!("{prefix}.pluck.decayMs"),
                        config_number(pluck, &["decayMs"], 1070),
                        100,
                        5000,
                        5,
                    ),
                    number_item(
                        "Brightness",
                        format!("{prefix}.pluck.brightnessPct"),
                        config_number(pluck, &["brightnessPct"], 65),
                        0,
                        100,
                        1,
                    ),
                    number_item(
                        "Pick Pos",
                        format!("{prefix}.pluck.pickPositionPct"),
                        config_number(pluck, &["pickPositionPct"], 25),
                        5,
                        50,
                        1,
                    ),
                    number_item(
                        "Pick Depth",
                        format!("{prefix}.pluck.pickDepthPct"),
                        config_number(pluck, &["pickDepthPct"], 65),
                        0,
                        100,
                        1,
                    ),
                    number_item(
                        "Stiffness",
                        format!("{prefix}.pluck.dispersionPct"),
                        config_number(pluck, &["dispersionPct"], 0),
                        0,
                        100,
                        1,
                    ),
                    number_item(
                        "Body Amt",
                        format!("{prefix}.pluck.bodyAmountPct"),
                        config_number(pluck, &["bodyAmountPct"], 0),
                        0,
                        100,
                        1,
                    ),
                    number_item(
                        "Body Freq",
                        format!("{prefix}.pluck.bodyFrequencyHz"),
                        config_number(pluck, &["bodyFrequencyHz"], 500),
                        100,
                        2000,
                        1,
                    ),
                ],
            ),
            group(
                "Filter",
                vec![
                    enum_item(
                        "Type",
                        format!("{prefix}.pluck.filter.type"),
                        vec!["lowpass", "highpass", "bandpass", "notch"],
                        selected_index(
                            &["lowpass", "highpass", "bandpass", "notch"],
                            pluck
                                .get("filter")
                                .and_then(|filter| filter.get("type"))
                                .and_then(serde_json::Value::as_str)
                                .unwrap_or("lowpass"),
                        ),
                    ),
                    number_item(
                        "Cutoff",
                        format!("{prefix}.pluck.filter.cutoffHz"),
                        cutoff_hz_to_display(config_number(pluck, &["filter", "cutoffHz"], 8000)),
                        0,
                        255,
                        1,
                    ),
                    number_item(
                        "Res",
                        format!("{prefix}.pluck.filter.resonance"),
                        config_number(pluck, &["filter", "resonance"], 0),
                        FILTER_RESONANCE.0,
                        FILTER_RESONANCE.1,
                        1,
                    ),
                    number_item(
                        "Env Amount",
                        format!("{prefix}.pluck.filter.envAmountPct"),
                        config_number(pluck, &["filter", "envAmountPct"], 0),
                        FILTER_ENV_AMOUNT_PCT.0,
                        FILTER_ENV_AMOUNT_PCT.1,
                        1,
                    ),
                    number_item(
                        "Key Tracking",
                        format!("{prefix}.pluck.filter.keyTrackingPct"),
                        config_number(pluck, &["filter", "keyTrackingPct"], 0),
                        FILTER_KEY_TRACKING_PCT.0,
                        FILTER_KEY_TRACKING_PCT.1,
                        1,
                    ),
                ],
            ),
            group(
                "Volume",
                vec![
                    number_item(
                        "Gain",
                        format!("{prefix}.pluck.amp.gainPct"),
                        config_number(pluck, &["amp", "gainPct"], 80),
                        0,
                        100,
                        1,
                    ),
                    number_item(
                        "Vel Sens",
                        format!("{prefix}.pluck.amp.velocitySensitivityPct"),
                        config_number(pluck, &["amp", "velocitySensitivityPct"], 100),
                        0,
                        100,
                        1,
                    ),
                ],
            ),
            pluck_env_group("Amp Env", prefix, "ampEnv", pluck, [0, 0, 100, 900]),
            pluck_env_group("Filter Env", prefix, "filterEnv", pluck, [5, 120, 70, 180]),
        ],
    )
}

fn pluck_env_group(
    label: &str,
    prefix: &str,
    env: &str,
    pluck: &serde_json::Value,
    defaults: [i32; 4],
) -> NativeMenuItem {
    group(
        label,
        vec![
            number_item(
                "Attack",
                format!("{prefix}.pluck.{env}.attackMs"),
                config_number(pluck, &[env, "attackMs"], defaults[0]),
                ENV_ATTACK_MS.0,
                ENV_ATTACK_MS.1,
                5,
            ),
            number_item(
                "Decay",
                format!("{prefix}.pluck.{env}.decayMs"),
                config_number(pluck, &[env, "decayMs"], defaults[1]),
                ENV_DECAY_MS.0,
                ENV_DECAY_MS.1,
                5,
            ),
            number_item(
                "Sustain",
                format!("{prefix}.pluck.{env}.sustainPct"),
                config_number(pluck, &[env, "sustainPct"], defaults[2]),
                ENV_SUSTAIN_PCT.0,
                ENV_SUSTAIN_PCT.1,
                1,
            ),
            number_item(
                "Release",
                format!("{prefix}.pluck.{env}.releaseMs"),
                config_number(pluck, &[env, "releaseMs"], defaults[3]),
                ENV_RELEASE_MS.0,
                ENV_RELEASE_MS.1,
                5,
            ),
        ],
    )
}
