use super::play_faders::FADERS_PAGE_KEY;
use super::{
    action_item, enum_item, enum_item_from_strings, group, keyed_group, launch_at_item,
    number_item, selected_index, transpose_settings_items, xy_pad_items, NativeMenuAction,
    NativeMenuConfig, NativeMenuItem, NativeMenuValue, PlatformAction,
};
use crate::native_menu::section_labels::PLAY_LABEL;
use crate::native_runner::play_fx::config::{
    play_fx_hidden_timing_row, play_fx_param_key, play_fx_param_specs, play_fx_targets,
    play_fx_types, PlayFxParam,
};
use crate::native_runner::play_pages::{PlayMode, PLAY_PAGES};

pub(super) fn play_group(config: &NativeMenuConfig) -> NativeMenuItem {
    let pages = PLAY_PAGES.iter().map(|page| {
        let children = match page.mode {
            PlayMode::Fx => play_fx_page_children(config),
            PlayMode::Xy => xy_pad_items(config),
            PlayMode::Transpose => transpose_settings_items(config.bend_glide_ms).into(),
            PlayMode::Launch => vec![launch_at_item(config.launch_at)],
            PlayMode::Faders => super::play_faders::faders_page_children(config),
            PlayMode::Mix
            | PlayMode::Pan
            | PlayMode::Route
            | PlayMode::Tempo
            | PlayMode::Lfo
            | PlayMode::Rate
            | PlayMode::TriggerGate => vec![],
        };
        let key = match page.mode {
            PlayMode::Faders => FADERS_PAGE_KEY.into(),
            mode => format!("play.page.{}", mode.wire_name()),
        };
        keyed_group(page.label, key, children)
    });
    group(PLAY_LABEL, pages.chain([recording_group()]).collect())
}

/// Recording sits in Play, after the pages: a take is part of a performance. Its actions keep
/// their `recording.*` wire names, so saved click bindings still run them.
fn recording_group() -> NativeMenuItem {
    let action = |label: &str, key: &str, action: PlatformAction| {
        action_item(label, key, NativeMenuAction::PlatformEffect(action))
    };
    group(
        "Recording",
        vec![
            action(
                "Rec Audio",
                "play.recording.audio",
                PlatformAction::RecordingStartAudio,
            ),
            action(
                "Rec A+V",
                "play.recording.audioOled",
                PlatformAction::RecordingStartAudioOled,
            ),
            action("Stop", "play.recording.stop", PlatformAction::RecordingStop),
        ],
    )
}

pub(super) fn play_fx_page_children(config: &NativeMenuConfig) -> Vec<NativeMenuItem> {
    play_fx_page_items(config)
        .into_iter()
        .chain([group("Aux Map", play_aux_map_items(config))])
        .collect()
}

fn play_aux_map_items(config: &NativeMenuConfig) -> Vec<NativeMenuItem> {
    play_fx_page_items(config)
        .into_iter()
        .filter(|item| {
            item.key
                .as_deref()
                .is_some_and(|key| play_fx_param_key(key).is_some())
                || matches!(
                    &item.value,
                    NativeMenuValue::Action(NativeMenuAction::PlatformEffect(
                        PlatformAction::PlayFxMap
                    ))
                )
        })
        .collect()
}

pub(super) fn play_fx_page_items(config: &NativeMenuConfig) -> Vec<NativeMenuItem> {
    let fx_types = play_fx_types().collect::<Vec<_>>();
    let targets = play_fx_targets();
    let mut children = vec![
        enum_item(
            "FX Type",
            "play.fx.type",
            fx_types.clone(),
            selected_index(&fx_types, &config.play_fx_type),
        ),
        enum_item_from_strings(
            "Insert",
            "play.fx.target",
            targets.clone(),
            targets
                .iter()
                .position(|target| target == &config.play_fx_target)
                .unwrap_or(0),
        ),
    ];
    let stored = |key: &str| {
        config
            .play_fx_params
            .get(key)
            .and_then(serde_json::Value::as_i64)
    };
    for spec in play_fx_param_specs(&config.play_fx_type) {
        if play_fx_hidden_timing_row(&config.play_fx_type, &stored, spec.key) {
            continue;
        }
        children.push(play_fx_param_row(
            &config.play_fx_type,
            spec,
            number_param(&config.play_fx_params, spec.key, spec.default),
        ));
    }
    children.push(action_item(
        "Assign",
        "play.fx.map",
        NativeMenuAction::PlatformEffect(PlatformAction::PlayFxMap),
    ));
    if config.play_fx_type != "none" {
        children.push(super::typed_slot::defaults_item(
            "play.fx",
            super::TypedSlot::PlayFx,
        ));
    }
    children
}

/// The menu row of Play FX `fx_type`'s parameter `spec`, showing `value`.
pub(crate) fn play_fx_param_row(fx_type: &str, spec: &PlayFxParam, value: i32) -> NativeMenuItem {
    number_item(
        spec.label,
        format!("play.fx.{fx_type}.{}", spec.key),
        value,
        spec.min,
        spec.max,
        spec.step,
    )
}

fn number_param(
    params: &serde_json::Map<String, serde_json::Value>,
    key: &str,
    default: i32,
) -> i32 {
    params
        .get(key)
        .and_then(serde_json::Value::as_i64)
        .map(|value| value as i32)
        .unwrap_or(default)
}
