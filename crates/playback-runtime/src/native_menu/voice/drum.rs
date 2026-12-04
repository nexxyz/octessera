use super::super::voice_config_read::config_number;
use super::super::voice_shaping_groups::json_filter_and_volume_groups;
use super::tile_stamp_items::tile_stamp_items;
use super::{
    action_item, bool_item, enum_item, enum_item_from_strings, factory_load_group,
    factory_preset_choices, group, number_item, selected_index, InstrumentMenuConfig,
    NativeMenuAction, NativeMenuItem,
};
use crate::native_menu::{FactoryLoadKind, PlatformAction};

const SOUNDS: [&str; 8] = [
    "kick",
    "snare",
    "closed_hat",
    "open_hat",
    "low_tom",
    "high_tom",
    "clap",
    "rim",
];
const DECAY_DEFAULTS: [i32; 8] = [420, 220, 85, 650, 500, 320, 240, 95];
const TONE_DEFAULTS: [i32; 8] = [35, 70, 90, 85, 50, 60, 80, 80];

fn sweep_defaults(style: usize) -> (i32, i32, i32, i32) {
    match style {
        0 => (24, 55, 12, 100),
        1 => (3, 25, 80, 100),
        2 | 3 => (0, 0, 95, 100),
        4 => (8, 70, 15, 100),
        5 => (6, 50, 15, 100),
        6 => (0, 0, 95, 100),
        _ => (0, 0, 35, 100),
    }
}

pub(super) fn drum_group(config: &InstrumentMenuConfig<'_>, prefix: &str) -> NativeMenuItem {
    let drum = &config.slot.drum_config;
    let selected_voice = config.drum_voice.min(7);
    let voice = drum_voice(drum, selected_voice).unwrap_or(&serde_json::Value::Null);
    let sound = voice_sound(drum, selected_voice);
    let style = selected_index(&SOUNDS, sound);
    let (sweep_semis, sweep_ms, noise_mix_pct, level_pct) = sweep_defaults(style);
    let voice_key = format!("{prefix}.drum.voices.{selected_voice}");
    let voice_labels = (0..8)
        .map(|index| format!("V{}: {}", index + 1, sound_label(voice_sound(drum, index))))
        .collect();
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
            vec![
                enum_item(
                    "Sound",
                    format!("{voice_key}.sound"),
                    SOUNDS.to_vec(),
                    style,
                ),
                number_item(
                    "Tune",
                    format!("{voice_key}.tuneSemis"),
                    config_number(voice, &["tuneSemis"], 0),
                    -12,
                    12,
                    1,
                ),
                number_item(
                    "Decay",
                    format!("{voice_key}.decayMs"),
                    config_number(voice, &["decayMs"], DECAY_DEFAULTS[style]),
                    20,
                    2000,
                    5,
                ),
                number_item(
                    "Tone",
                    format!("{voice_key}.tonePct"),
                    config_number(voice, &["tonePct"], TONE_DEFAULTS[style]),
                    0,
                    100,
                    1,
                ),
                number_item(
                    "Attack",
                    format!("{voice_key}.attackMs"),
                    config_number(voice, &["attackMs"], 0),
                    0,
                    50,
                    1,
                ),
                number_item(
                    "Sweep Pitch",
                    format!("{voice_key}.sweepSemis"),
                    config_number(voice, &["sweepSemis"], sweep_semis),
                    0,
                    36,
                    1,
                ),
                number_item(
                    "Sweep Time",
                    format!("{voice_key}.sweepMs"),
                    config_number(voice, &["sweepMs"], sweep_ms),
                    0,
                    200,
                    1,
                ),
                number_item(
                    "Noise",
                    format!("{voice_key}.noiseMixPct"),
                    config_number(voice, &["noiseMixPct"], noise_mix_pct),
                    0,
                    100,
                    1,
                ),
                number_item(
                    "Level",
                    format!("{voice_key}.levelPct"),
                    config_number(voice, &["levelPct"], level_pct),
                    0,
                    100,
                    1,
                ),
            ],
        ),
    ];
    children.extend(tile_stamp_items(config, prefix, true));
    let [filter, volume] = json_filter_and_volume_groups(&format!("{prefix}.drum"), drum, 20_000);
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
        velocity_levels_group(drum, prefix),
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
        volume,
    ]);
    group("Drum", children)
}

fn velocity_levels_group(drum: &serde_json::Value, prefix: &str) -> NativeMenuItem {
    let levels = [
        ("High", "high", 120),
        ("Medium", "medium", 85),
        ("Low", "low", 45),
    ];
    group(
        "Vel Levels",
        levels
            .into_iter()
            .map(|(label, level, default)| {
                number_item(
                    label,
                    format!("{prefix}.drum.velocityLevels.{level}"),
                    config_number(drum, &["velocityLevels", level], default),
                    1,
                    127,
                    1,
                )
            })
            .collect(),
    )
}

fn drum_voice(drum: &serde_json::Value, index: usize) -> Option<&serde_json::Value> {
    drum.get("voices").and_then(|voices| voices.get(index))
}

fn voice_sound(drum: &serde_json::Value, index: usize) -> &str {
    drum_voice(drum, index)
        .and_then(|voice| voice.get("sound"))
        .and_then(serde_json::Value::as_str)
        .unwrap_or(SOUNDS[index])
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
