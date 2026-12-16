use super::super::sample_browser_menu::sample_browser_group;
use super::super::voice_config_read::{config_number, config_string};
use super::super::voice_shaping_groups::{
    config_row_value, filter_group, shaping_group, shaping_item,
};
use super::tile_stamp_items::tile_stamp_items;
use super::{
    action_item, bool_item, enum_item, factory_load_group, group, number_item, selected_index,
    InstrumentMenuConfig, NativeMenuAction, NativeMenuItem,
};
use crate::native_menu::{
    sample_display_name, NativeMenuPick, NativeMenuValue, NativeSampleAvailability,
    NativeSamplePlayback, SAMPLER_KITS, SAMPLE_LOOP_FADE_MAX_MS, SAMPLE_LOOP_MODES,
    SAMPLE_START_MAX_PCT,
};
use crate::native_menu::{FactoryLoadKind, PlatformAction};
use crate::native_runner::voice_param_rows::{SAMPLE_GAIN_ROW, SAMPLE_TUNE_ROW};
use crate::native_runner::voice_shaping_rows::{
    ShapingRow, AMP_ENV_ROWS, FILTER_ENV_ROWS, VEL_SENS_ROW,
};

pub(super) fn sampler_group(config: &InstrumentMenuConfig<'_>, prefix: &str) -> NativeMenuItem {
    let sample_slot = config.slot.selected_sample_slot.min(7);
    let voice_key = format!("{prefix}.sample");
    let mut children = vec![
        factory_load_group(
            FactoryLoadKind::SampleKit,
            config.index,
            "Kit",
            SAMPLER_KITS.iter().map(|(id, label, _)| (*id, *label)),
        ),
        enum_item(
            "Sample Slot",
            format!("{prefix}.sample.selectedSlot"),
            vec!["1", "2", "3", "4", "5", "6", "7", "8"],
            sample_slot,
        ),
        sample_edit_group(config, prefix, sample_slot),
    ];
    children.extend(tile_stamp_items(
        config,
        prefix,
        config.slot.sample_velocity_levels_enabled,
    ));
    children.extend([
        action_item(
            "Assign",
            format!("sample.assign.{}.{}", config.index, sample_slot),
            NativeMenuAction::PlatformEffect(PlatformAction::SampleAssign {
                instrument_slot: config.index,
                sample_slot,
            }),
        ),
        shaping_item(
            &voice_key,
            &SAMPLE_TUNE_ROW,
            i32::from(config.slot.sample_tune_semis),
        ),
        bool_item(
            "Follow Transp.",
            format!("{prefix}.sample.followTranspose"),
            config.slot.sample_follow_transpose,
        ),
        bool_item(
            "Follow Pitch",
            format!("{prefix}.sample.followPitch"),
            config.slot.sample_follow_pitch,
        ),
    ]);
    let filter = &config.slot.sample_filter;
    let env_rows = |rows: &'static [ShapingRow], env| {
        rows.iter()
            .map(move |row| (row, config_number(env, &row.path[1..], row.default)))
    };
    children.extend([
        filter_group(
            &voice_key,
            config_string(filter, &["type"], "lowpass"),
            |row| config_row_value(filter, row, &row.path[1..]),
        ),
        sample_level_group(config, prefix, &voice_key),
        shaping_group(
            "Amp Env",
            &voice_key,
            env_rows(&AMP_ENV_ROWS, &config.slot.sample_amp_env),
        ),
        shaping_group(
            "Filter Env",
            &voice_key,
            env_rows(&FILTER_ENV_ROWS, &config.slot.sample_filter_env),
        ),
    ]);
    group("Sampler", children)
}

/// The selected slot's Edit group: its sample, Browse, Start and Loop rows; Loop Start and Loop
/// End show while it loops, Loop Fade while it loops forward.
fn sample_edit_group(
    config: &InstrumentMenuConfig<'_>,
    prefix: &str,
    sample_slot: usize,
) -> NativeMenuItem {
    let slot_key = format!("{prefix}.sample.slots.{sample_slot}");
    let playback = config.slot.sample_playback[sample_slot];
    let mut items = vec![
        loaded_sample_item(
            config.index,
            sample_slot,
            &config.slot.sample_paths,
            config.sample_availability,
        ),
        sample_browser_group(
            config.index,
            sample_slot,
            config
                .slot
                .sample_paths
                .get(sample_slot)
                .and_then(Option::as_deref),
            config.sample_browser,
            config.sample_favourite_dirs,
            config.sample_builtin_favourite_dirs,
        ),
    ];
    items.extend(
        ["startPct", "loop"]
            .into_iter()
            .filter_map(|field| sample_slot_playback_item(&slot_key, &playback, field)),
    );
    if playback.loop_mode != "off" {
        items.extend([
            number_item(
                "Loop Start",
                format!("{slot_key}.loopStartPct"),
                i32::from(playback.loop_start_pct),
                0,
                i32::from(SAMPLE_START_MAX_PCT),
                1,
            ),
            number_item(
                "Loop End",
                format!("{slot_key}.loopEndPct"),
                i32::from(playback.loop_end_pct),
                1,
                100,
                1,
            ),
        ]);
    }
    if playback.loop_mode == "forward" {
        items.push(number_item(
            "Loop Fade",
            format!("{slot_key}.loopFadeMs"),
            i32::from(playback.loop_fade_ms),
            0,
            i32::from(SAMPLE_LOOP_FADE_MAX_MS),
            1,
        ));
    }
    group("Edit", items)
}

/// A sample slot's Start (`startPct`) or Loop (`loop`) row under `slot_key`; the Sampler shows
/// the selected slot's, and a binding to another slot's reads it from here.
pub(crate) fn sample_slot_playback_item(
    slot_key: &str,
    playback: &NativeSamplePlayback,
    field: &str,
) -> Option<NativeMenuItem> {
    match field {
        "startPct" => Some(number_item(
            "Start",
            format!("{slot_key}.startPct"),
            i32::from(playback.start_pct),
            0,
            i32::from(SAMPLE_START_MAX_PCT),
            1,
        )),
        "loop" => Some(enum_item(
            "Loop",
            format!("{slot_key}.loop"),
            SAMPLE_LOOP_MODES.to_vec(),
            selected_index(&SAMPLE_LOOP_MODES, playback.loop_mode),
        )),
        _ => None,
    }
}

/// Gain, Vel Sens, Base Vel and the velocity levels Tile Level stamps.
fn sample_level_group(
    config: &InstrumentMenuConfig<'_>,
    prefix: &str,
    voice_key: &str,
) -> NativeMenuItem {
    let mut items = vec![
        shaping_item(
            voice_key,
            &SAMPLE_GAIN_ROW,
            i32::from(config.slot.sample_gain_pct),
        ),
        shaping_item(
            voice_key,
            &VEL_SENS_ROW,
            i32::from(config.slot.sample_amp_velocity_sensitivity_pct),
        ),
        number_item(
            "Base Vel",
            format!("{prefix}.sample.baseVelocity"),
            i32::from(config.slot.sample_base_velocity),
            1,
            127,
            1,
        ),
    ];
    let enabled = config.slot.sample_velocity_levels_enabled;
    let mut levels = vec![bool_item(
        "Enabled",
        format!("{prefix}.sample.velocityLevelsEnabled"),
        enabled,
    )];
    if enabled {
        levels.extend(
            velocity_levels_group(
                &format!("{prefix}.sample.velocityLevels"),
                [
                    config.slot.sample_velocity_high,
                    config.slot.sample_velocity_medium,
                    config.slot.sample_velocity_low,
                ],
            )
            .children,
        );
    }
    items.push(group("Vel Levels", levels));
    group("Level", items)
}

/// The High, Medium and Low velocities stamp levels play, under `key`: a Sampler's or a Link
/// layer's note stamps'.
pub(in crate::native_menu) fn velocity_levels_group(key: &str, levels: [u8; 3]) -> NativeMenuItem {
    let rows = ["High", "Medium", "Low"].into_iter().zip(levels);
    group(
        "Vel Levels",
        rows.map(|(label, level)| {
            number_item(
                label,
                format!("{key}.{}", label.to_lowercase()),
                i32::from(level),
                1,
                127,
                1,
            )
        })
        .collect(),
    )
}

fn loaded_sample_item(
    instrument_slot: usize,
    sample_slot: usize,
    sample_paths: &[Option<String>],
    sample_availability: &[NativeSampleAvailability],
) -> NativeMenuItem {
    let path = sample_paths
        .get(sample_slot)
        .and_then(Option::as_deref)
        .unwrap_or("(empty)");
    let availability = sample_availability
        .get(sample_slot)
        .copied()
        .unwrap_or(NativeSampleAvailability::Unknown);
    let name = if path == "(empty)" {
        path.to_string()
    } else {
        sample_display_name(path, availability)
    };
    let browse_dir = sample_parent_dir(path);
    NativeMenuItem {
        label: format!("S{}: {name}", sample_slot + 1),
        breadcrumb: None,
        key: Some(format!(
            "sample.loaded:{instrument_slot}:{sample_slot}:{path}"
        )),
        value: NativeMenuValue::Action(NativeMenuAction::PlatformEffect(
            PlatformAction::SampleOpen {
                instrument_slot,
                sample_slot,
                dir: browse_dir,
            },
        )),
        children: vec![],
        pick: NativeMenuPick::Value,
    }
}

fn sample_parent_dir(path: &str) -> String {
    let mut parts = path
        .split('/')
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>();
    let _ = parts.pop();
    parts.join("/")
}
