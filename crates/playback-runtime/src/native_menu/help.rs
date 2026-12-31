use super::{
    ClickPickerSlot, HelpBoard, NativeMenuAction, NativeMenuHelpTarget, NativeMenuItem,
    NativeMenuValue,
};
use crate::native_runner::ModulationAxis;

#[cfg(test)]
pub(super) fn collect_help_targets(
    item: &NativeMenuItem,
    path: String,
    board: HelpBoard,
    targets: &mut Vec<NativeMenuHelpTarget>,
) {
    for child in &item.children {
        if child.label.is_empty() {
            continue;
        }
        let child_path = canonicalize_help_path(&format!("{path} > {}", child.label));
        targets.push(menu_help_target(&child_path, child, board));
        if !child.children.is_empty() {
            collect_help_targets(child, child_path, board, targets);
        }
    }
}

pub(super) fn menu_help_target(
    path: &str,
    item: &NativeMenuItem,
    board: HelpBoard,
) -> NativeMenuHelpTarget {
    let (key, kind) = match &item.value {
        NativeMenuValue::Group => keyed_item_help_target(item, "group"),
        NativeMenuValue::Enum { .. } => keyed_item_help_target(item, "enum"),
        NativeMenuValue::Number { .. } => keyed_item_help_target(item, "number"),
        NativeMenuValue::Bool { .. } => keyed_item_help_target(item, "bool"),
        NativeMenuValue::Text { .. } => keyed_item_help_target(item, "text"),
        NativeMenuValue::Action(action) => menu_action_help_target(action),
    };
    NativeMenuHelpTarget {
        path: path.to_string(),
        key,
        kind,
        label: item.label.clone(),
        board,
    }
}

fn keyed_item_help_target(item: &NativeMenuItem, kind: &str) -> (String, String) {
    (item_key_help_target(item), kind.into())
}

fn item_key_help_target(item: &NativeMenuItem) -> String {
    item.key
        .as_ref()
        .map(|key| format!("key:{}", canonicalize_help_key(key)))
        .unwrap_or_default()
}

pub(super) fn canonicalize_help_path(path: &str) -> String {
    let parts = path
        .split(" > ")
        .map(|part| {
            if part.starts_with('L') && part.contains(':') {
                "L*: *".into()
            } else if part.starts_with('I') && part.contains(':') {
                if part == path.rsplit(" > ").next().unwrap_or(part) {
                    let number = part
                        .chars()
                        .skip(1)
                        .take_while(|ch| ch.is_ascii_digit())
                        .collect::<String>();
                    format!("Instrument {number}")
                } else {
                    "Instrument *".into()
                }
            } else if part.starts_with('B') && part.contains(':') {
                "B*: *".into()
            } else {
                part.to_string()
            }
        })
        .collect::<Vec<_>>();
    parts.join(" > ")
}

fn canonicalize_help_key(key: &str) -> String {
    let parts = key.split('.').collect::<Vec<_>>();
    parts
        .iter()
        .enumerate()
        .map(|(index, part)| {
            if part.chars().all(|ch| ch.is_ascii_digit())
                && !(index >= 4
                    && parts.get(index - 2) == Some(&"paramMods")
                    && ModulationAxis::from_wire_name(parts[index - 1]).is_some())
            {
                "*"
            } else {
                part
            }
        })
        .collect::<Vec<_>>()
        .join(".")
}

fn menu_action_help_target(action: &NativeMenuAction) -> (String, String) {
    match action {
        NativeMenuAction::RestartActiveLayer | NativeMenuAction::RestartLayer { .. } => {
            ("action:restart_layer".into(), "action".into())
        }
        NativeMenuAction::SelectBehavior(behavior_id) => (
            format!("action:behavior_select:{behavior_id}"),
            "action".into(),
        ),
        NativeMenuAction::SelectLayerBehavior { behavior_id, .. } => (
            format!("action:behavior_select:{behavior_id}"),
            "action".into(),
        ),
        NativeMenuAction::SelectNoteSet { note_set_id, .. } => (
            format!("action:note_set_select:{note_set_id}"),
            "action".into(),
        ),
        NativeMenuAction::NavigateBack => ("action:navigate_back".into(), "action".into()),
        NativeMenuAction::BehaviorAction(action_type)
        | NativeMenuAction::LayerBehaviorAction { action_type, .. } => (
            format!("action:behavior_action:{action_type}"),
            "action".into(),
        ),
        NativeMenuAction::SetParamBinding { binding, .. } => (
            format!("key:{}", canonicalize_help_key(&binding.key)),
            binding.kind.clone(),
        ),
        NativeMenuAction::ClearParamBinding { .. } => {
            ("action:param_clear".into(), "action".into())
        }
        NativeMenuAction::SetClick {
            action: Some(action),
            ..
        } => menu_action_help_target(action),
        NativeMenuAction::SetClick { slot, .. } => {
            let key = match slot {
                ClickPickerSlot::Aux { .. } => "action:aux_click_set_target",
                ClickPickerSlot::FaderTile { .. } => "action:fader_tile_set_action",
            };
            (key.into(), "action".into())
        }
        NativeMenuAction::CloneInstrument { .. } => {
            ("action:instrument_clone".into(), "action".into())
        }
        NativeMenuAction::ResetInstrument { .. } => {
            ("action:instrument_reset".into(), "action".into())
        }
        NativeMenuAction::TypeDefaults(_) => ("action:type_defaults".into(), "action".into()),
        NativeMenuAction::PlatformEffect(effect) => {
            (format!("action:{}", effect.as_wire()), "action".into())
        }
    }
}
