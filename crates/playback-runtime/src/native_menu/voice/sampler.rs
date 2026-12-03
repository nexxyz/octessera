use super::super::sample_browser_menu::sample_browser_group;
use super::super::voice_config_read::{config_number, config_string, cutoff_hz_to_display};
use super::super::voice_env_groups::sample_env_group;
use super::tile_stamp_items::tile_stamp_items;
use super::{
    action_item, bool_item, enum_item, factory_load_group, group, number_item, selected_index,
    InstrumentMenuConfig, NativeMenuAction, NativeMenuItem,
};
use crate::native_menu::{
    sample_display_name, NativeMenuPick, NativeMenuValue, NativeSampleAvailability,
    NativeSamplePlayback, SAMPLER_KITS, SAMPLE_GAIN_MAX_PCT, SAMPLE_LOOP_FADE_MAX_MS,
    SAMPLE_LOOP_MODES, SAMPLE_START_MAX_PCT,
};
use crate::native_menu::{FactoryLoadKind, PlatformAction};
use crate::native_menu::{FILTER_ENV_AMOUNT_PCT, FILTER_KEY_TRACKING_PCT, FILTER_RESONANCE};

pub(super) fn sampler_group(config: &InstrumentMenuConfig<'_>, prefix: &str) -> NativeMenuItem {
    let sample_slot = config.slot.selected_sample_slot.min(7);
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
    children.extend(sample_playback_items(
        &format!("{prefix}.sample.slots.{sample_slot}"),
        config.slot.sample_playback[config.slot.selected_sample_slot],
    ));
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
        number_item(
            "Tune",
            format!("{prefix}.sample.tuneSemis"),
            i32::from(config.slot.sample_tune_semis),
            -24,
            24,
            1,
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
        number_item(
            "Gain",
            format!("{prefix}.sample.amp.gainPct"),
            i32::from(config.slot.sample_gain_pct),
            0,
            i32::from(SAMPLE_GAIN_MAX_PCT),
            1,
        ),
        number_item(
            "Base Vel",
            format!("{prefix}.sample.baseVelocity"),
            i32::from(config.slot.sample_base_velocity),
            1,
            127,
            1,
        ),
        bool_item(
            "Vel Levels",
            format!("{prefix}.sample.velocityLevelsEnabled"),
            config.slot.sample_velocity_levels_enabled,
        ),
    ]);
    if config.slot.sample_velocity_levels_enabled {
        children.push(velocity_levels_group(config, prefix));
    }
    children.extend([
        group(
            "Filter",
            vec![
                enum_item(
                    "Type",
                    format!("{prefix}.sample.filter.type"),
                    vec!["lowpass", "highpass", "bandpass", "notch"],
                    selected_index(
                        &["lowpass", "highpass", "bandpass", "notch"],
                        config_string(&config.slot.sample_filter, &["type"], "lowpass"),
                    ),
                ),
                number_item(
                    "Cutoff",
                    format!("{prefix}.sample.filter.cutoffHz"),
                    cutoff_hz_to_display(config_number(
                        &config.slot.sample_filter,
                        &["cutoffHz"],
                        20_000,
                    )),
                    0,
                    255,
                    1,
                ),
                number_item(
                    "Res",
                    format!("{prefix}.sample.filter.resonance"),
                    config_number(&config.slot.sample_filter, &["resonance"], 0),
                    FILTER_RESONANCE.0,
                    FILTER_RESONANCE.1,
                    1,
                ),
                number_item(
                    "Env Amount",
                    format!("{prefix}.sample.filter.envAmountPct"),
                    config_number(&config.slot.sample_filter, &["envAmountPct"], 0),
                    FILTER_ENV_AMOUNT_PCT.0,
                    FILTER_ENV_AMOUNT_PCT.1,
                    1,
                ),
                number_item(
                    "Key Tracking",
                    format!("{prefix}.sample.filter.keyTrackingPct"),
                    config_number(&config.slot.sample_filter, &["keyTrackingPct"], 0),
                    FILTER_KEY_TRACKING_PCT.0,
                    FILTER_KEY_TRACKING_PCT.1,
                    1,
                ),
            ],
        ),
        number_item(
            "Vel Sens",
            format!("{prefix}.sample.amp.velocitySensitivityPct"),
            i32::from(config.slot.sample_amp_velocity_sensitivity_pct),
            0,
            100,
            1,
        ),
        sample_env_group("Amp Env", prefix, "ampEnv", &config.slot.sample_amp_env),
        sample_env_group(
            "Filter Env",
            prefix,
            "filterEnv",
            &config.slot.sample_filter_env,
        ),
    ]);
    group("Sampler", children)
}

/// The selected slot's Start and Loop rows; Loop Start and Loop End show while it loops, Loop
/// Fade while it loops forward.
fn sample_playback_items(slot_key: &str, playback: NativeSamplePlayback) -> Vec<NativeMenuItem> {
    let mut items = vec![
        number_item(
            "Start",
            format!("{slot_key}.startPct"),
            i32::from(playback.start_pct),
            0,
            i32::from(SAMPLE_START_MAX_PCT),
            1,
        ),
        enum_item(
            "Loop",
            format!("{slot_key}.loop"),
            SAMPLE_LOOP_MODES.to_vec(),
            selected_index(&SAMPLE_LOOP_MODES, playback.loop_mode),
        ),
    ];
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
    items
}

fn velocity_levels_group(config: &InstrumentMenuConfig<'_>, prefix: &str) -> NativeMenuItem {
    group(
        "Vel Levels",
        vec![
            number_item(
                "High",
                format!("{prefix}.sample.velocityLevels.high"),
                i32::from(config.slot.sample_velocity_high),
                1,
                127,
                1,
            ),
            number_item(
                "Medium",
                format!("{prefix}.sample.velocityLevels.medium"),
                i32::from(config.slot.sample_velocity_medium),
                1,
                127,
                1,
            ),
            number_item(
                "Low",
                format!("{prefix}.sample.velocityLevels.low"),
                i32::from(config.slot.sample_velocity_low),
                1,
                127,
                1,
            ),
        ],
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
