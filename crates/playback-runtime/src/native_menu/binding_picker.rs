use super::binding_behavior::behavior_binding_groups;
use super::binding_link::{link_binding_group, link_global_binding_items};
use super::binding_picker_rows::show_picker_binding;
use super::binding_picker_voice::instrument_binding_groups;
use super::binding_tree::binding_action;
use super::binding_tree::{binding_group_from_items, binding_tree_from_menu_item};
use super::bindings::{launch_at_item, transpose_settings_items, xy_settings_items};
use super::fx::{fx_buses_group, global_fx_group};
use super::play::play_fx_page_items;
use super::section_labels::{LINK_LABEL, PLAY_LABEL, SHAPE_LABEL};
use super::{
    action_item, group, keyed_group, mark_active, number_item, NativeMenuAction, NativeMenuConfig,
    NativeMenuItem,
};
use super::{NativeMenuPick, NativeMenuValue, NativeParamBindingSpec};
use crate::native_runner::play_pages::faders::FADER_COUNT;
use crate::native_runner::ChangeAt;

pub(super) const PLAY_FX_BINDING_GROUP: &str = "binding.group.play_fx";

pub(super) fn axis_binding_label(label: &str, binding: Option<&NativeParamBindingSpec>) -> String {
    binding
        .and_then(|binding| binding.label.as_deref().or(Some(binding.key.as_str())))
        .map(|binding_label| format!("{label}: {binding_label}"))
        .unwrap_or_else(|| format!("{label}: (none)"))
}

/// A picker row `prefix: <binding>` whose list picks the binding for `target`. It holds only
/// its `(none)`, Current and Range rows; the list opens from the menu's shared parameter tree.
pub(super) fn parameter_picker_group(
    prefix: &str,
    target: String,
    current: Option<&NativeParamBindingSpec>,
) -> NativeMenuItem {
    let mut picker = NativeMenuItem {
        label: format!("{prefix}: "),
        breadcrumb: None,
        key: Some(target.clone()),
        value: NativeMenuValue::Group,
        children: vec![action_item(
            "(none)",
            format!("{target}.none"),
            NativeMenuAction::ClearParamBinding {
                target: target.clone(),
            },
        )],
        pick: NativeMenuPick::Value,
    };
    show_picker_binding(&mut picker, &target, current);
    picker
}

/// A saved binding that kept only its key (an Aux turn) takes the label of its picker entry.
pub(super) fn labelled_binding(
    binding: &NativeParamBindingSpec,
    items: &[NativeMenuItem],
) -> NativeParamBindingSpec {
    let mut binding = binding.clone();
    if binding.label.is_none() {
        binding.label = entry_label_for_key(items, &binding.key);
    }
    binding
}

fn entry_label_for_key(items: &[NativeMenuItem], key: &str) -> Option<String> {
    items.iter().find_map(|item| match &item.value {
        NativeMenuValue::Action(NativeMenuAction::SetParamBinding { binding, .. })
            if binding.key == key =>
        {
            Some(item.label.clone())
        }
        _ => entry_label_for_key(&item.children, key),
    })
}

/// Points a parameter picker at the parameter bound to `key` and the groups that hold it, or
/// at `(none)`; its Current row is a shortcut, not the list entry.
pub(super) fn mark_active_binding(children: &mut [NativeMenuItem], key: Option<&str>) {
    mark_active(children, &|item| match &item.value {
        NativeMenuValue::Action(NativeMenuAction::ClearParamBinding { .. }) => key.is_none(),
        NativeMenuValue::Action(NativeMenuAction::SetParamBinding { target, binding }) => {
            key == Some(binding.key.as_str())
                && item
                    .key
                    .as_deref()
                    .and_then(|row| row.strip_prefix(target.as_str()))
                    != Some(".current")
        }
        _ => false,
    });
}

pub(super) fn parameter_picker_group_numeric(
    prefix: &str,
    target: String,
    current: Option<&NativeParamBindingSpec>,
) -> NativeMenuItem {
    parameter_picker_group(prefix, target, current.filter(|b| b.kind == "number"))
}

pub(super) fn current_binding_rows(
    target: &str,
    binding: &NativeParamBindingSpec,
) -> Vec<NativeMenuItem> {
    let mut rows = vec![action_item(
        format!(
            "Current: {}",
            binding.label.as_deref().unwrap_or(&binding.key)
        ),
        format!("{target}.current"),
        NativeMenuAction::SetParamBinding {
            target: target.into(),
            binding: binding.clone(),
        },
    )];
    let steps_its_key = target.starts_with("aux:")
        || target.starts_with("shiftAux:")
        || target == super::play_faders::FADER_TILE_TARGET;
    if binding.kind == "number" && !steps_its_key {
        rows.push(range_item("Range Min", target, "rangeMin", binding));
        rows.push(range_item("Range Max", target, "rangeMax", binding));
    }
    rows
}

pub(super) fn keep_numeric_binding_item(
    item: NativeMenuItem,
    target: &str,
) -> Option<NativeMenuItem> {
    keep_binding_items(item, &|binding| {
        binding.kind == "number"
            && !is_lfo_config_key(&binding.key)
            && (!is_lfo_target_picker(target)
                || crate::native_runner::is_live_link_lfo_target_for_picker(&binding.key))
    })
}

/// `item` with only the entries `keep` takes, and none of the groups it leaves empty.
pub(super) fn keep_binding_items(
    mut item: NativeMenuItem,
    keep: &dyn Fn(&NativeParamBindingSpec) -> bool,
) -> Option<NativeMenuItem> {
    if let NativeMenuValue::Action(NativeMenuAction::SetParamBinding { binding, .. }) = &item.value
    {
        return keep(binding).then_some(item);
    }
    item.children = item
        .children
        .into_iter()
        .filter_map(|item| keep_binding_items(item, keep))
        .collect();
    match item.value {
        NativeMenuValue::Group if item.children.is_empty() => None,
        _ => Some(item),
    }
}

/// Whether `key` is a setting of the mapping `target` itself, such as a CC In slot's own Invert,
/// which that mapping may not move: a source driving its own setting would feed back.
pub(crate) fn is_own_setting(target: &str, key: &str) -> bool {
    if matches!(target, "xy:x" | "xy:y") {
        return key.starts_with("play.xy.");
    }
    if let Some((column, _)) = target
        .strip_prefix("play.faders.")
        .and_then(|rest| rest.split_once('.'))
    {
        return key.starts_with(&format!("play.faders.{column}."));
    }
    if let Some(slot) = target
        .strip_prefix("midiCc.")
        .and_then(|rest| rest.strip_suffix(".target"))
    {
        return key
            .strip_prefix("midiCc.")
            .and_then(|rest| rest.split_once('.'))
            .is_some_and(|(own, _)| own == slot);
    }
    if let Some(rest) = target.strip_prefix("param:") {
        let mut parts = rest.split(':');
        if let (Some(layer), Some(axis), Some(slot)) = (parts.next(), parts.next(), parts.next()) {
            return key == format!("layers.{layer}.paramMods.{axis}.{slot}.invert");
        }
    }
    false
}

fn is_lfo_config_key(key: &str) -> bool {
    key.starts_with("linkLfos.")
}

pub(super) fn is_lfo_target_picker(target: &str) -> bool {
    target.starts_with("linkLfos.") && target.ends_with(".target")
}

fn range_item(
    label: &str,
    target: &str,
    suffix: &str,
    binding: &NativeParamBindingSpec,
) -> NativeMenuItem {
    let min = binding.min.unwrap_or(0);
    let max = binding.max.unwrap_or(127);
    let low = min.min(max);
    let high = min.max(max);
    let value = match suffix {
        "rangeMin" => binding.user_min.unwrap_or(min),
        "rangeMax" => binding.user_max.unwrap_or(max),
        _ => min,
    }
    .clamp(low, high);
    number_item(
        label,
        format!("{target}.{suffix}"),
        value,
        low,
        high,
        binding.step.unwrap_or(1).max(1),
    )
}

pub(super) fn parameter_tree_groups(
    target: &str,
    config: &NativeMenuConfig,
) -> Vec<NativeMenuItem> {
    let mut groups = Vec::new();

    groups.extend(behavior_binding_groups(config, target));

    let link_groups = config
        .layer_labels
        .iter()
        .enumerate()
        .filter_map(|(index, label)| link_binding_group(index, label, config, target))
        .chain(link_global_binding_items(config, target))
        .collect::<Vec<_>>();
    groups.push(keyed_group(LINK_LABEL, "binding.group.link", link_groups));

    let mut voice_children = instrument_binding_groups(config, target);
    if let Some(item) = binding_tree_from_menu_item(&fx_buses_group(config.fx_buses), target) {
        voice_children.push(item);
    }
    if let Some(item) = binding_tree_from_menu_item(
        &global_fx_group(config.global_fx_slots, config.global_fx_params),
        target,
    ) {
        voice_children.push(item);
    }
    if !voice_children.is_empty() {
        groups.push(keyed_group(
            SHAPE_LABEL,
            "binding.group.shape",
            voice_children,
        ));
    }

    groups.extend(play_fx_binding_group(&play_fx_page_items(config), target));

    groups
}

/// Play's picker group: the FX page's rows, then each Fader's Inverts and the XY pad's settings,
/// Bend Glide and Launch At.
pub(super) fn play_fx_binding_group(
    items: &[NativeMenuItem],
    target: &str,
) -> Option<NativeMenuItem> {
    let faders = (0..FADER_COUNT)
        .map(|column| {
            let label = format!("F{}", column + 1);
            let invert = |side: &str, field: &str| {
                binding_action(
                    &format!("{label} {side}"),
                    &format!("play.faders.{column}.{field}"),
                    "bool",
                    None,
                    None,
                    None,
                    vec![],
                    target,
                )
            };
            group(
                format!("Fader {}", column + 1),
                vec![
                    invert("Invert", "invert"),
                    invert("S+Invert", "shiftInvert"),
                ],
            )
        })
        .collect();
    let xy = binding_group_from_items("XY", &xy_settings_items([false; 2], 0, ""), target);
    let transpose = binding_group_from_items("Transpose", &transpose_settings_items(0), target);
    let launch = binding_group_from_items("Launch", &[launch_at_item(ChangeAt::Bar)], target);
    let children = binding_group_from_items("Play FX", items, target)
        .into_iter()
        .chain([group("Faders", faders)])
        .chain(xy)
        .chain(transpose)
        .chain(launch)
        .collect();
    Some(keyed_group(PLAY_LABEL, PLAY_FX_BINDING_GROUP, children))
}
