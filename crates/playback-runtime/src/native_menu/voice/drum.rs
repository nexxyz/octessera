use super::super::voice_config_read::config_number;
use super::super::voice_shaping_groups::{
    config_row_value, json_filter_and_level_groups, shaping_group, shaping_item,
};
use super::tile_stamp_items::tile_stamp_items;
use super::{
    action_item, bool_item, enum_item, enum_item_from_strings, factory_load_group,
    factory_preset_choices, group, number_item, selected_index, InstrumentMenuConfig,
    NativeMenuAction, NativeMenuItem,
};
use crate::native_menu::{FactoryLoadKind, PlatformAction};
use crate::native_runner::voice_param_rows::DRUM_VOICE_ROWS;
use crate::native_runner::voice_shaping_rows::FILTER_ENV_ROWS;
use crate::native_runner::{
    drum_velocity_levels_enabled, drum_voice_default, DEFAULT_BASE_VELOCITY, DRUM_SOUNDS,
};

pub(super) fn drum_group(config: &InstrumentMenuConfig<'_>, prefix: &str) -> NativeMenuItem {
    let drum = &config.slot.drum_config;
    let selected_voice = config.drum_voice.min(7);
    let voice = drum_voice(drum, selected_voice).unwrap_or(&serde_json::Value::Null);
    let sound = voice_sound(drum, selected_voice);
    let style = selected_index(&DRUM_SOUNDS, sound);
    let defaults = drum_voice_default(DRUM_SOUNDS[style]).expect("fixed drum sound");
    let voice_key = format!("{prefix}.drum.voices.{selected_voice}");
    let voice_labels = (0..8)
        .map(|index| format!("V{}: {}", index + 1, sound_label(voice_sound(drum, index))))
        .collect();
    let levels_enabled = drum_velocity_levels_enabled(drum);
    let mut children = vec![
        factory_load_group(
            FactoryLoadKind::DrumKit,
            config.index,
            "Kit",
            factory_preset_choices("drum"),
        ),
        enum_item_from_strings(
            "Voice",
            format!("{prefix}.drum.voice"),
            voice_labels,
            selected_voice,
        ),
        group(
            "Edit",
            [enum_item(
                "Sound",
                format!("{voice_key}.sound"),
                DRUM_SOUNDS.to_vec(),
                style,
            )]
            .into_iter()
            .chain(DRUM_VOICE_ROWS.iter().map(|row| {
                let fallback = config_number(&defaults, row.path, 0);
                shaping_item(&voice_key, row, config_number(voice, row.path, fallback))
            }))
            .collect(),
        ),
    ];
    children.extend(tile_stamp_items(config, prefix, levels_enabled));
    let [filter, mut level] = json_filter_and_level_groups(&format!("{prefix}.drum"), drum);
    level.children.extend([
        number_item(
            "Base Vel",
            format!("{prefix}.drum.baseVelocity"),
            config_number(drum, &["baseVelocity"], i32::from(DEFAULT_BASE_VELOCITY)),
            1,
            127,
            1,
        ),
        velocity_levels_group(drum, prefix, levels_enabled),
    ]);
    children.extend([
        action_item(
            "Assign",
            format!("drum.assign.{}.{selected_voice}", config.index),
            NativeMenuAction::PlatformEffect(PlatformAction::DrumAssign {
                slot: config.index,
                voice: selected_voice,
            }),
        ),
        action_item(
            "Preview",
            format!("drum.preview.{}.{selected_voice}", config.index),
            NativeMenuAction::PlatformEffect(PlatformAction::DrumPreview {
                slot: config.index,
                voice: selected_voice,
            }),
        ),
        bool_item(
            "Follow Transp.",
            format!("{prefix}.drum.followTranspose"),
            drum.get("followTranspose")
                .and_then(serde_json::Value::as_bool)
                .unwrap_or(false),
        ),
        bool_item(
            "Follow Pitch",
            format!("{prefix}.drum.followPitch"),
            drum.get("followPitch")
                .and_then(serde_json::Value::as_bool)
                .unwrap_or(false),
        ),
        filter,
        level,
        shaping_group(
            "Filter Env",
            &format!("{prefix}.drum"),
            FILTER_ENV_ROWS
                .iter()
                .map(|row| (row, config_row_value(drum, row, row.path))),
        ),
    ]);
    group("Drum", children)
}

/// The Vel Levels switch, then High, Medium and Low while it is on.
fn velocity_levels_group(drum: &serde_json::Value, prefix: &str, enabled: bool) -> NativeMenuItem {
    let levels = [
        ("High", "high", 120),
        ("Medium", "medium", 85),
        ("Low", "low", 45),
    ];
    let switch = bool_item(
        "Enabled",
        format!("{prefix}.drum.velocityLevelsEnabled"),
        enabled,
    );
    let rows = levels
        .into_iter()
        .filter(|_| enabled)
        .map(|(label, level, default)| {
            number_item(
                label,
                format!("{prefix}.drum.velocityLevels.{level}"),
                config_number(drum, &["velocityLevels", level], default),
                1,
                127,
                1,
            )
        });
    group("Vel Levels", std::iter::once(switch).chain(rows).collect())
}

fn drum_voice(drum: &serde_json::Value, index: usize) -> Option<&serde_json::Value> {
    drum.get("voices").and_then(|voices| voices.get(index))
}

fn voice_sound(drum: &serde_json::Value, index: usize) -> &str {
    drum_voice(drum, index)
        .and_then(|voice| voice.get("sound"))
        .and_then(serde_json::Value::as_str)
        .unwrap_or(DRUM_SOUNDS[index])
}

fn sound_label(sound: &str) -> &str {
    match sound {
        "kick" => "Kick",
        "snare" => "Snare",
        "closed_hat" => "Closed Hat",
        "open_hat" => "Open Hat",
        "low_tom" => "Low Tom",
        "high_tom" => "High Tom",
        "clap" => "Clap",
        "rim" => "Rim",
        _ => sound,
    }
}
