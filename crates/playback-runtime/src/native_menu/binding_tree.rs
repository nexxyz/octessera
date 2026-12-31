use super::{
    action_item, group, NativeMenuAction, NativeMenuItem, NativeMenuValue, NativeParamBindingSpec,
};
use crate::native_runner::voice_param_rows::{fm_row, pluck_row, DRUM_VOICE_ROWS};
use crate::native_runner::voice_shaping_rows::{row_in, shaping_row};

pub(super) fn binding_group_from_items(
    label: &str,
    items: &[NativeMenuItem],
) -> Option<NativeMenuItem> {
    let children = items
        .iter()
        .filter_map(binding_tree_from_menu_item)
        .collect::<Vec<_>>();
    if children.is_empty() {
        None
    } else {
        Some(group(label, children))
    }
}

/// `item` as the parameter pickers' shared tree lists it, with no target until a picker opens.
pub(super) fn binding_tree_from_menu_item(item: &NativeMenuItem) -> Option<NativeMenuItem> {
    binding_tree_in_group(item, None)
}

fn binding_tree_in_group(
    item: &NativeMenuItem,
    parent: Option<&NativeMenuItem>,
) -> Option<NativeMenuItem> {
    if let Some(mut binding) = binding_spec_from_item(item) {
        name_group_switch(&mut binding, item, parent);
        return Some(binding_action(binding));
    }
    let children = item
        .children
        .iter()
        .filter_map(|child| binding_tree_in_group(child, Some(item)))
        .collect::<Vec<_>>();
    if children.is_empty() {
        None
    } else {
        Some(group(item.label.clone(), children))
    }
}

/// An instrument's or layer's group `Enabled` switch binds under the group's name (`Vibrato`,
/// `Vel Levels`), so its toasts and targets tell the switches of one instrument or layer apart.
/// An LFO's switch is its own (`LFO1 Enabled`).
pub(super) fn name_group_switch(
    binding: &mut NativeParamBindingSpec,
    item: &NativeMenuItem,
    parent: Option<&NativeMenuItem>,
) {
    if let (Some(parent), NativeMenuValue::Bool { .. }) = (parent, &item.value) {
        if item.label == "Enabled"
            && (binding.key.starts_with("instruments.") || binding.key.starts_with("layers."))
        {
            binding.label = Some(parent.label.clone());
        }
    }
}

fn binding_spec_from_item(item: &NativeMenuItem) -> Option<NativeParamBindingSpec> {
    let key = item.key.as_ref()?;
    if is_excluded_binding_key(key) {
        return None;
    }
    let label = if let Some((voice, _)) = drum_voice_field(key) {
        format!("V{} {}", voice + 1, item.label)
    } else if key.contains(".fm.") {
        format!("FM {}", item.label)
    } else if let Some((slot, _)) = key
        .split_once(".sample.slots.")
        .and_then(|(_, rest)| rest.split_once('.'))
    {
        format!("S{} {}", slot.parse::<usize>().ok()? + 1, item.label)
    } else {
        delay_stamp_label(item)
    };
    binding_spec(item, key.clone(), label)
}

/// What a binding to `item`'s value keeps of it, under `label`, or a switch under its own.
pub(super) fn binding_spec(
    item: &NativeMenuItem,
    key: String,
    label: String,
) -> Option<NativeParamBindingSpec> {
    let mut spec = NativeParamBindingSpec {
        key,
        label: Some(label),
        kind: "number".into(),
        min: None,
        max: None,
        step: None,
        user_min: None,
        user_max: None,
        options: vec![],
        invert: false,
    };
    match &item.value {
        NativeMenuValue::Number { min, max, step, .. } => {
            (spec.min, spec.max, spec.step) = (Some(*min), Some(*max), Some(*step));
        }
        NativeMenuValue::Enum { options, .. } => {
            spec.kind = "enum".into();
            spec.options.clone_from(options);
        }
        NativeMenuValue::Bool { .. } => {
            spec.kind = "bool".into();
            spec.label = Some(item.label.clone());
        }
        _ => return None,
    }
    Some(spec)
}

fn is_excluded_binding_key(key: &str) -> bool {
    key == "behaviorId"
        || key == "playMode"
        || key.split_once(".fm.").is_some_and(|(_, field)| {
            !matches!(field, "ratio" | "filter.type")
                && !fm_row(field).is_some_and(|row| row.bindable)
        })
        || key.split_once(".pluck.").is_some_and(|(_, field)| {
            field != "filter.type" && !pluck_row(field).is_some_and(|row| row.bindable)
        })
        || key.contains(".drum.") && !is_bindable_drum_key(key)
        || key.contains(".tile.")
        || key
            .split_once(".midiDrum.")
            .is_some_and(|(_, field)| !matches!(field, "enabled" | "channel" | "gateMs"))
        || key.ends_with(".noteOff")
        || key.ends_with(".bendRange")
        || key.ends_with(".gateMode")
        || key.ends_with(".gateNote")
        || key.contains(".sample.slots.") && !key.ends_with(".startPct") && !key.ends_with(".loop")
        || key.ends_with(".name")
        || key.ends_with(".autoName")
        || key.ends_with(".seeded")
        || key.ends_with(".clone")
        || key.ends_with(".reset")
        || key.contains(".mapping.")
        || key.ends_with(".triggerProbability.map")
        || key.ends_with(".delayStamps.map")
        || key.ends_with(".arp.assign")
        || key.ends_with(".pitch.mode")
        || key.ends_with(".pitch.assign")
}

/// A Delay Stamp row's label with its stamp, `S2 Delay`, so the stamps' bindings tell apart.
pub(super) fn delay_stamp_label(item: &NativeMenuItem) -> String {
    item.key
        .as_deref()
        .and_then(|key| key.split_once(".delayStamps.")?.1.split_once('.'))
        .and_then(|(stamp, _)| stamp.parse::<u8>().ok())
        .map_or_else(
            || item.label.clone(),
            |stamp| format!("S{} {}", stamp + 1, item.label),
        )
}

fn drum_voice_field(key: &str) -> Option<(u8, &str)> {
    let (voice, field) = key.split_once(".drum.voices.")?.1.split_once('.')?;
    Some((voice.parse::<u8>().ok().filter(|voice| *voice < 8)?, field))
}

fn is_bindable_drum_key(key: &str) -> bool {
    let Some((_, field)) = key.split_once(".drum.") else {
        return false;
    };
    is_bindable_shaping_field(field)
        || matches!(
            field,
            "filter.type"
                | "voice"
                | "followTranspose"
                | "followPitch"
                | "baseVelocity"
                | "velocityLevelsEnabled"
        )
        || field.starts_with("velocityLevels.")
        || drum_voice_field(key)
            .and_then(|(_, field)| row_in(&DRUM_VOICE_ROWS, field))
            .is_some_and(|row| row.bindable)
}

/// Drum kits offer their shaping rows' bindable ones; Synth offers every row.
fn is_bindable_shaping_field(field: &str) -> bool {
    shaping_row(field, true).is_some_and(|row| row.bindable)
}

fn binding_action(binding: NativeParamBindingSpec) -> NativeMenuItem {
    action_item(
        binding.label.clone().unwrap_or_else(|| binding.key.clone()),
        format!(".{}", binding.key),
        NativeMenuAction::SetParamBinding {
            target: String::new(),
            binding,
        },
    )
}
