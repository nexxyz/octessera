use super::binding_picker_rows::picker_entry_for_action;
use super::click_picker_actions::menu_action_groups;
use super::model_search::find_item_by_action;
use super::model_shown_rows::is_hidden;
use super::section_labels::RESTART_LAYER_LABEL;
use super::{
    action_item, group, mark_active, NativeMenuAction, NativeMenuConfig, NativeMenuItem,
    NativeMenuPick, NativeMenuValue,
};

const BEHAVIOR_GROUP_LABEL: &str = "Behavior";
const BEHAVIOR_KEY_PART: &str = ".behavior.";
const RESTART_KEY: &str = "restart";

/// What a click picker binds: one side of an Aux encoder's click, or one side of the Play
/// Faders Tile Map.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ClickPickerSlot {
    Aux { index: usize, shifted: bool },
    FaderTile { shifted: bool },
}

impl ClickPickerSlot {
    /// The prefix of every row key in the picker.
    pub(super) fn key_root(self) -> String {
        match self {
            Self::Aux { index, shifted } => {
                format!("{}{}.click", click_key_prefix(shifted), index + 1)
            }
            Self::FaderTile { shifted: false } => "play.faders.tile.action".into(),
            Self::FaderTile { shifted: true } => "play.faders.tile.shiftAction".into(),
        }
    }

    fn label_prefix(self) -> &'static str {
        match self {
            Self::Aux { shifted: false, .. } => "Click",
            Self::Aux { shifted: true, .. } => "S+Click",
            Self::FaderTile { shifted: false } => "Action",
            Self::FaderTile { shifted: true } => "S+Action",
        }
    }

    pub(super) fn action(self, action: Option<Box<NativeMenuAction>>) -> NativeMenuAction {
        match self {
            Self::Aux { index, shifted } => aux_click_action(index, action, shifted),
            Self::FaderTile { shifted } => NativeMenuAction::SetFaderTileAction { shifted, action },
        }
    }
}

/// The actions an Aux click can run, as a picker that binds them to `slot`.
pub(super) fn click_picker_group(
    slot: ClickPickerSlot,
    current: Option<&NativeMenuAction>,
    config: &NativeMenuConfig,
) -> NativeMenuItem {
    let root = slot.key_root();
    let mut children = vec![action_item(
        "(none)",
        format!("{root}.none"),
        slot.action(None),
    )];
    children.extend(behavior_actions_group(
        slot,
        config.active_layer_index,
        &config.build_items,
    ));
    children.extend(menu_action_groups(slot, config));
    let mut picker = NativeMenuItem {
        pick: NativeMenuPick::Value,
        ..group(slot.label_prefix(), children)
    };
    let bound_label = current.and_then(|action| config_bound_behavior_action_label(config, action));
    show_click_binding(&mut picker, slot, current, bound_label);
    picker
}

/// The behavior actions among a layer's Build `items`, bound on that layer; `None` when it has
/// none.
fn behavior_actions_group(
    slot: ClickPickerSlot,
    layer_index: usize,
    items: &[NativeMenuItem],
) -> Option<NativeMenuItem> {
    let root = slot.key_root();
    let actions = items
        .iter()
        .filter_map(|item| match &item.value {
            NativeMenuValue::Action(NativeMenuAction::BehaviorAction(action)) => Some(action_item(
                item.label.clone(),
                format!("{root}{BEHAVIOR_KEY_PART}{action}"),
                slot.action(Some(Box::new(NativeMenuAction::LayerBehaviorAction {
                    layer_index,
                    action_type: action.clone(),
                }))),
            )),
            NativeMenuValue::Action(NativeMenuAction::RestartActiveLayer) => Some(action_item(
                item.label.clone(),
                format!("{root}{BEHAVIOR_KEY_PART}{RESTART_KEY}"),
                slot.action(Some(Box::new(NativeMenuAction::RestartLayer {
                    layer_index,
                }))),
            )),
            _ => None,
        })
        .collect::<Vec<_>>();
    (!actions.is_empty()).then(|| group(BEHAVIOR_GROUP_LABEL, actions))
}

/// Whether `key` is a row of an Aux Click or Tile Map Action picker's Behavior group.
pub(super) fn is_behavior_action_row_key(key: &str) -> bool {
    key.split_once(BEHAVIOR_KEY_PART)
        .is_some_and(|(root, _)| root.ends_with(".click") || root.starts_with("play.faders.tile."))
}

/// Swaps a click picker's Behavior group for the actions of the active layer's Build `items`.
/// An action bound on another layer keeps its name: switching layers renames no bound action. One
/// bound on the active layer that its new behavior lacks reads `assigned`, as a full build shows.
pub(super) fn show_click_behavior_actions(
    picker: &mut NativeMenuItem,
    slot: ClickPickerSlot,
    layer_index: usize,
    items: &[NativeMenuItem],
) {
    picker
        .children
        .retain(|item| item.label != BEHAVIOR_GROUP_LABEL);
    let current_key = format!("{}.current", slot.key_root());
    let current = picker
        .children
        .iter()
        .find(|item| item.key.as_deref() == Some(current_key.as_str()))
        .and_then(|item| match &item.value {
            NativeMenuValue::Action(
                NativeMenuAction::SetAuxClick { action, .. }
                | NativeMenuAction::SetShiftAuxClick { action, .. }
                | NativeMenuAction::SetFaderTileAction { action, .. },
            ) => action.as_deref().cloned(),
            _ => None,
        });
    if let Some(group) = behavior_actions_group(slot, layer_index, items) {
        let at = (1 + usize::from(current.is_some())).min(picker.children.len());
        picker.children.insert(at, group);
    }
    let bound_label = match &current {
        Some(NativeMenuAction::LayerBehaviorAction {
            layer_index: bound_layer,
            action_type,
        }) if *bound_layer == layer_index => behavior_action_label(items, action_type),
        Some(NativeMenuAction::RestartLayer {
            layer_index: bound_layer,
        }) if *bound_layer == layer_index => items
            .iter()
            .any(|item| item.value == NativeMenuValue::Action(NativeMenuAction::RestartActiveLayer))
            .then(|| RESTART_LAYER_LABEL.into()),
        _ => picker
            .label
            .split_once(": ")
            .map(|(_, name)| name.to_owned()),
    };
    show_click_binding(picker, slot, current.as_ref(), bound_label);
}

/// The click picker for `slot` among `container`'s rows, found by its `(none)` row.
pub(super) fn click_picker_mut(
    container: &mut NativeMenuItem,
    slot: ClickPickerSlot,
) -> Option<&mut NativeMenuItem> {
    let none_key = format!("{}.none", slot.key_root());
    container.children.iter_mut().find(|picker| {
        picker.children.first().and_then(|row| row.key.as_deref()) == Some(none_key.as_str())
    })
}

/// The Build label of a behavior action or Restart Layer bound on any layer, which the picker's
/// list (the active layer's actions) may not hold.
fn config_bound_behavior_action_label(
    config: &NativeMenuConfig,
    action: &NativeMenuAction,
) -> Option<String> {
    match action {
        NativeMenuAction::LayerBehaviorAction {
            layer_index,
            action_type,
        } => behavior_action_label(
            &config
                .layer_rows
                .behavior_target_items_for_layer(*layer_index),
            action_type,
        ),
        NativeMenuAction::RestartLayer { layer_index } => (!config
            .layer_rows
            .behavior_target_items_for_layer(*layer_index)
            .is_empty())
        .then(|| RESTART_LAYER_LABEL.into()),
        _ => None,
    }
}

/// The label of the row among a layer's Build `items` that runs `action_type`.
pub(crate) fn behavior_action_label(items: &[NativeMenuItem], action_type: &str) -> Option<String> {
    items.iter().find_map(|item| match &item.value {
        NativeMenuValue::Action(NativeMenuAction::BehaviorAction(current))
            if current == action_type =>
        {
            Some(item.label.clone())
        }
        _ => None,
    })
}

/// Whether the row among a layer's Build `items` that runs `action_type` is there and shown.
pub(crate) fn behavior_action_shown(items: &[NativeMenuItem], action_type: &str) -> bool {
    items.iter().any(|item| {
        matches!(&item.value, NativeMenuValue::Action(NativeMenuAction::BehaviorAction(current))
            if current == action_type)
            && !is_hidden(item, items)
    })
}

pub(super) fn click_key_prefix(shifted: bool) -> &'static str {
    if shifted {
        "shift_aux"
    } else {
        "aux"
    }
}

/// Shows a Click picker's binding: its Current row, its pointer and the action's name in its
/// label (its own entry's, else `bound_label`); `assigned` until the whole menu names an action
/// neither holds.
pub(super) fn show_click_binding(
    picker: &mut NativeMenuItem,
    slot: ClickPickerSlot,
    current: Option<&NativeMenuAction>,
    bound_label: Option<String>,
) {
    let current_key = format!("{}.current", slot.key_root());
    picker
        .children
        .retain(|item| item.key.as_deref() != Some(current_key.as_str()));
    if let Some(action) = current {
        let at = 1.min(picker.children.len());
        picker.children.insert(
            at,
            action_item(
                "Current",
                current_key.clone(),
                slot.action(Some(Box::new(action.clone()))),
            ),
        );
    }
    let picked = slot.action(current.cloned().map(Box::new));
    mark_active(&mut picker.children, &|item| {
        matches!(&item.value, NativeMenuValue::Action(action) if *action == picked)
            && item.key.as_deref() != Some(current_key.as_str())
    });
    let name = match current {
        Some(_) => entry_label_for_action(&picker.children, &picked, &current_key)
            .or(bound_label)
            .unwrap_or_else(|| "assigned".into()),
        None => "(none)".into(),
    };
    picker.label = format!("{}: {name}", slot.label_prefix());
}

fn entry_label_for_action(
    items: &[NativeMenuItem],
    action: &NativeMenuAction,
    current_key: &str,
) -> Option<String> {
    items.iter().find_map(|item| match &item.value {
        NativeMenuValue::Action(entry) if entry == action => {
            (item.key.as_deref() != Some(current_key)).then(|| item.label.clone())
        }
        _ => entry_label_for_action(&item.children, action, current_key),
    })
}

/// A Click picker whose list does not hold its bound action (one bound with Fn + click on another
/// menu row) takes that row's label from the whole menu.
pub(super) fn name_click_pickers_from_menu(root: &mut NativeMenuItem, tree: &[NativeMenuItem]) {
    let mut unnamed = Vec::new();
    collect_unnamed_click_pickers(root, &mut Vec::new(), &mut unnamed);
    for (path, action) in unnamed {
        let Some(name) = find_item_by_action(root, &action)
            .or_else(|| picker_entry_for_action(root, tree, &action))
            .map(|item| item.label.clone())
        else {
            continue;
        };
        let picker = path
            .iter()
            .fold(&mut *root, |node, index| &mut node.children[*index]);
        if let Some((prefix, _)) = picker.label.split_once(": ") {
            picker.label = format!("{prefix}: {name}");
        }
    }
}

fn collect_unnamed_click_pickers(
    node: &NativeMenuItem,
    path: &mut Vec<usize>,
    out: &mut Vec<(Vec<usize>, NativeMenuAction)>,
) {
    for (index, child) in node.children.iter().enumerate() {
        path.push(index);
        if let Some(action) = unnamed_click_action(child) {
            out.push((path.clone(), action));
        } else if child.pick != NativeMenuPick::Value {
            collect_unnamed_click_pickers(child, path, out);
        }
        path.pop();
    }
}

/// The bound action of a Click picker that points at none of its entries.
fn unnamed_click_action(picker: &NativeMenuItem) -> Option<NativeMenuAction> {
    if picker.pick != NativeMenuPick::Value
        || picker
            .children
            .iter()
            .any(|child| child.pick == NativeMenuPick::Active)
    {
        return None;
    }
    picker.children.iter().find_map(|child| match &child.value {
        NativeMenuValue::Action(
            NativeMenuAction::SetAuxClick {
                action: Some(action),
                ..
            }
            | NativeMenuAction::SetShiftAuxClick {
                action: Some(action),
                ..
            },
        ) => Some((**action).clone()),
        _ => None,
    })
}

fn aux_click_action(
    index: usize,
    action: Option<Box<NativeMenuAction>>,
    shifted: bool,
) -> NativeMenuAction {
    if shifted {
        NativeMenuAction::SetShiftAuxClick { index, action }
    } else {
        NativeMenuAction::SetAuxClick { index, action }
    }
}
