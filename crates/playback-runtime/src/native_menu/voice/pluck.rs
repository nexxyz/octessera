use super::super::voice_shaping_groups::{
    config_row_value, json_voice_shaping_groups, shaping_group,
};
use super::{
    factory_load_group, factory_preset_choices, group, InstrumentMenuConfig, NativeMenuItem,
};
use crate::native_menu::FactoryLoadKind;
use crate::native_runner::voice_param_rows::PLUCK_STRING_ROWS;

pub(super) fn pluck_group(config: &InstrumentMenuConfig<'_>, prefix: &str) -> NativeMenuItem {
    let pluck = &config.slot.pluck_config;
    let voice_key = format!("{prefix}.pluck");
    let mut children = vec![
        factory_load_group(
            FactoryLoadKind::PluckPreset,
            config.index,
            "Preset",
            factory_preset_choices("pluck"),
        ),
        shaping_group(
            "String",
            &voice_key,
            PLUCK_STRING_ROWS
                .iter()
                .map(|row| (row, config_row_value(pluck, row, row.path, row.default))),
        ),
    ];
    children.extend(json_voice_shaping_groups(
        &voice_key,
        pluck,
        8000,
        [0, 0, 100, 900],
    ));
    group("Plucked", children)
}
