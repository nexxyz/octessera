use super::super::voice_shaping_groups::{
    config_row_value, json_voice_shaping_groups, shaping_group, shaping_item,
};
use super::{
    enum_item, factory_load_group, factory_preset_choices, group, selected_index,
    InstrumentMenuConfig, NativeMenuItem,
};
use crate::native_menu::FactoryLoadKind;
use crate::native_runner::voice_param_rows::{FM_TONE_ROWS, INDEX_ENV_ROWS};

pub(super) fn fm_group(config: &InstrumentMenuConfig<'_>, prefix: &str) -> NativeMenuItem {
    let fm = &config.slot.fm_config;
    let voice_key = format!("{prefix}.fm");
    let mut children = vec![
        factory_load_group(
            FactoryLoadKind::FmPreset,
            config.index,
            "Preset",
            factory_preset_choices("fm"),
        ),
        group(
            "Tone",
            [enum_item(
                "Ratio",
                format!("{prefix}.fm.ratio"),
                vec!["0.5", "1", "2", "3", "4", "5", "6", "8"],
                selected_index(
                    &["0.5", "1", "2", "3", "4", "5", "6", "8"],
                    fm.get("ratio")
                        .and_then(serde_json::Value::as_str)
                        .unwrap_or("2"),
                ),
            )]
            .into_iter()
            .chain(
                FM_TONE_ROWS
                    .iter()
                    .map(|row| shaping_item(&voice_key, row, config_row_value(fm, row, row.path))),
            )
            .collect(),
        ),
        shaping_group(
            "Index Env",
            &voice_key,
            INDEX_ENV_ROWS
                .iter()
                .map(|row| (row, config_row_value(fm, row, row.path))),
        ),
    ];
    children.extend(json_voice_shaping_groups(&voice_key, fm));
    group("FM", children)
}
