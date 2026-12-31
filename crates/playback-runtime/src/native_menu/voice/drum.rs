use super::super::voice_config_read::config_number;
use super::super::voice_shaping_groups::{
    config_row_value, json_filter_and_level_groups, shaping_group, shaping_item,
};
use super::pad_stamp_items::pad_stamp_items;
use super::{
    action_item, bool_item, enum_item, enum_item_from_strings, factory_load_group,
    factory_preset_choices, group, number_item, selected_index, InstrumentMenuConfig,
    NativeMenuAction, NativeMenuItem,
};
use crate::native_menu::{FactoryLoadKind, PlatformAction};
use crate::native_runner::drum_pads::NativeDrumPads;
use crate::native_runner::voice_param_rows::DRUM_VOICE_ROWS;
use crate::native_runner::voice_shaping_rows::FILTER_ENV_ROWS;
use crate::native_runner::{drum_voice_default, DRUM_SOUNDS};

pub(super) fn drum_group(config: &InstrumentMenuConfig<'_>, prefix: &str) -> NativeMenuItem {
    let drum = &config.slot.drum_config;
    let pads = &config.slot.drum_pads;
    let selected_voice = config.drum_voice.min(7);
    let voice = drum_voice(drum, selected_voice).unwrap_or(&serde_json::Value::Null);
    let sound = voice_sound(drum, selected_voice);
    let style = selected_index(&DRUM_SOUNDS, sound);
    let defaults = drum_voice_default(DRUM_SOUNDS[style]).expect("fixed drum sound");
    let voice_key = format!("{prefix}.drum.voices.{selected_voice}");
    let levels_enabled = pads.velocity_levels_enabled;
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
            drum_voice_labels(drum),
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
    children.extend(pad_stamp_items(config, prefix, levels_enabled));
    let [filter, mut level] = json_filter_and_level_groups(&format!("{prefix}.drum"), drum);
    level.children.extend([
        number_item(
            "Base Vel",
            format!("{prefix}.drum.baseVelocity"),
            i32::from(pads.base_velocity),
            1,
            127,
            1,
        ),
        velocity_levels_group(pads, prefix),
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
            pads.follow_transpose,
        ),
        bool_item(
            "Follow Pitch",
            format!("{prefix}.drum.followPitch"),
            pads.follow_pitch,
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
fn velocity_levels_group(pads: &NativeDrumPads, prefix: &str) -> NativeMenuItem {
    let levels = [
        ("High", "high", pads.velocity_high),
        ("Medium", "medium", pads.velocity_medium),
        ("Low", "low", pads.velocity_low),
    ];
    let switch = bool_item(
        "Enabled",
        format!("{prefix}.drum.velocityLevelsEnabled"),
        pads.velocity_levels_enabled,
    );
    let rows = levels
        .into_iter()
        .filter(|_| pads.velocity_levels_enabled)
        .map(|(label, level, velocity)| {
            number_item(
                label,
                format!("{prefix}.drum.velocityLevels.{level}"),
                i32::from(velocity),
                1,
                127,
                1,
            )
        });
    group("Vel Levels", std::iter::once(switch).chain(rows).collect())
}

/// The choices of the Voice row, each voice named after its sound.
pub(crate) fn drum_voice_labels(drum: &serde_json::Value) -> Vec<String> {
    (0..8)
        .map(|index| format!("V{}: {}", index + 1, sound_label(voice_sound(drum, index))))
        .collect()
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
