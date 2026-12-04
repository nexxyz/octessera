use super::super::voice_config_read::config_number;
use super::super::voice_shaping_groups::json_voice_shaping_groups;
use super::{
    factory_load_group, factory_preset_choices, group, number_item, InstrumentMenuConfig,
    NativeMenuItem,
};
use crate::native_menu::FactoryLoadKind;

pub(super) fn pluck_group(config: &InstrumentMenuConfig<'_>, prefix: &str) -> NativeMenuItem {
    let pluck = &config.slot.pluck_config;
    let mut children = vec![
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
    ];
    children.extend(json_voice_shaping_groups(
        &format!("{prefix}.pluck"),
        pluck,
        8000,
        [0, 0, 100, 900],
    ));
    group("Plucked", children)
}
