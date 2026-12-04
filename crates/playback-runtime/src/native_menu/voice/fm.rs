use super::super::voice_config_read::config_number;
use super::super::voice_shaping_groups::{
    config_row_value, json_voice_shaping_groups, shaping_group,
};
use super::{
    enum_item, factory_load_group, factory_preset_choices, group, number_item, selected_index,
    InstrumentMenuConfig, NativeMenuItem,
};
use crate::native_menu::FactoryLoadKind;
use crate::native_runner::voice_shaping_rows::INDEX_ENV_ROWS;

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
            vec![
                enum_item(
                    "Ratio",
                    format!("{prefix}.fm.ratio"),
                    vec!["0.5", "1", "2", "3", "4", "5", "6", "8"],
                    selected_index(
                        &["0.5", "1", "2", "3", "4", "5", "6", "8"],
                        fm.get("ratio")
                            .and_then(serde_json::Value::as_str)
                            .unwrap_or("2"),
                    ),
                ),
                number_item(
                    "Fine",
                    format!("{prefix}.fm.ratioFineCents"),
                    config_number(fm, &["ratioFineCents"], 0),
                    -100,
                    100,
                    1,
                ),
                number_item(
                    "Index",
                    format!("{prefix}.fm.index"),
                    config_number(fm, &["index"], 50),
                    0,
                    100,
                    1,
                ),
                number_item(
                    "Vel to Index",
                    format!("{prefix}.fm.velocityToIndexPct"),
                    config_number(fm, &["velocityToIndexPct"], 0),
                    0,
                    100,
                    1,
                ),
                number_item(
                    "Mod Shape",
                    format!("{prefix}.fm.modShapePct"),
                    config_number(fm, &["modShapePct"], 0),
                    0,
                    100,
                    1,
                ),
                number_item(
                    "Mod Mix",
                    format!("{prefix}.fm.modMixPct"),
                    config_number(fm, &["modMixPct"], 0),
                    0,
                    100,
                    1,
                ),
            ],
        ),
        shaping_group(
            "Index Env",
            &voice_key,
            INDEX_ENV_ROWS
                .iter()
                .zip([0, 250, 20, 120])
                .map(|(row, fallback)| (row, config_row_value(fm, row, &row.path, fallback))),
        ),
    ];
    children.extend(json_voice_shaping_groups(
        &voice_key,
        fm,
        20_000,
        [5, 300, 70, 350],
    ));
    group("FM", children)
}
