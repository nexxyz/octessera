use super::binding_picker::parameter_picker_group;
use super::binding_picker_rows::name_parameter_pickers;
use super::click_picker::{
    click_picker_group, click_picker_mut, show_click_behavior_actions, show_click_binding,
    ClickPickerSlot,
};
use super::model_search::{find_item_by_key_mut, find_item_path_by_key};
use super::section_labels::PLAY_LABEL;
use super::{
    action_item, bool_item, enum_item, group, keyed_group, number_item, selected_index,
    shown_while, NativeMenuAction, NativeMenuConfig, NativeMenuItem, NativeMenuModel,
    PlatformAction,
};
use crate::native_runner::play_pages::faders::{FADER_COUNT, FADER_SIDE_FIELDS};
use platform_core::ShownWhile;

/// The Tile Map's parameter picker; a param tile steps its key like an Aux turn.
pub(crate) const FADER_TILE_TARGET: &str = "play.faders.tile.target";
pub(crate) const FADER_TILE_TYPES: [&str; 3] = ["none", "action", "param"];
const TILE_MAP_KEY: &str = "play.faders.tile";
pub(crate) const FADERS_PAGE_KEY: &str = "play.page.faders";

/// The row labels of a Faders column's two sides: the plain press and the Shift + press target.
const SIDE_LABELS: [(&str, &str); 2] = [("Target", "Invert"), ("S+Target", "S+Invert")];

/// Action Cols, then what it leaves in effect: Tile Map with any action column, and the faders its
/// columns, counted from the right, do not cover.
pub(super) fn faders_page_children(config: &NativeMenuConfig) -> Vec<NativeMenuItem> {
    let mut children = config
        .faders
        .targets
        .iter()
        .enumerate()
        .map(|(column, targets)| {
            let rows = SIDE_LABELS
                .iter()
                .zip(&FADER_SIDE_FIELDS)
                .zip(targets)
                .flat_map(|(((label, invert_label), fields), target)| {
                    [
                        parameter_picker_group(
                            label,
                            format!("play.faders.{column}.{}", fields.target),
                            target.as_ref(),
                        ),
                        shown_while(
                            ShownWhile::TargetPicked,
                            bool_item(
                                *invert_label,
                                format!("play.faders.{column}.{}", fields.invert),
                                target.as_ref().is_some_and(|binding| binding.invert),
                            ),
                        ),
                    ]
                })
                .collect();
            let mut fader = group(format!("Fader {}", column + 1), rows);
            fader.breadcrumb = Some(format!("F{}", column + 1));
            shown_while(
                ShownWhile::Below {
                    field: "actionCols",
                    limit: (FADER_COUNT - column) as i32,
                },
                fader,
            )
        })
        .collect::<Vec<_>>();
    children.insert(
        0,
        number_item(
            "Action Cols",
            "play.faders.actionCols",
            i32::from(config.faders.action_cols),
            0,
            8,
            1,
        ),
    );
    children.insert(
        1,
        shown_while(
            ShownWhile::AnyAbove {
                limit: 0,
                groups: &[&["actionCols"]],
            },
            keyed_group("Tile Map", TILE_MAP_KEY, tile_map_children(config)),
        ),
    );
    children
}

/// Type first; then the action pickers or the parameter picker the type needs; then Assign.
fn tile_map_children(config: &NativeMenuConfig) -> Vec<NativeMenuItem> {
    let faders = &config.faders;
    let mut children = vec![enum_item(
        "Type",
        "play.faders.tile.type",
        FADER_TILE_TYPES.to_vec(),
        selected_index(&FADER_TILE_TYPES, &faders.tile_type),
    )];
    match faders.tile_type.as_str() {
        "action" => {
            for (shifted, action) in [false, true].into_iter().zip(&faders.tile_actions) {
                let slot = ClickPickerSlot::FaderTile { shifted };
                children.push(click_picker_group(slot, action.as_ref(), config));
            }
        }
        "param" => children.push(parameter_picker_group(
            "Target",
            FADER_TILE_TARGET.into(),
            faders.tile_target.as_ref(),
        )),
        _ => {}
    }
    children.push(action_item(
        "Assign",
        "play.faders.tile.map",
        NativeMenuAction::PlatformEffect(PlatformAction::FaderTileMap),
    ));
    children
}

impl NativeMenuModel {
    /// Rebuilds the Tile Map rows in place after a Type change.
    pub fn show_fader_tile_rows(&mut self, config: &NativeMenuConfig) {
        let open_path = self.open_path_rows();
        if let Some(tile_map) = find_item_by_key_mut(&mut self.root, TILE_MAP_KEY) {
            tile_map.children = tile_map_children(config);
            name_parameter_pickers(tile_map, &self.parameter_tree);
        }
        self.keep_open_path(&open_path);
    }

    /// Shows a Tile Map Action or S+Action binding on its picker, named `bound_label` when its
    /// list does not hold the action.
    pub fn show_fader_tile_action(
        &mut self,
        shifted: bool,
        action: Option<&NativeMenuAction>,
        bound_label: Option<String>,
    ) {
        let slot = ClickPickerSlot::FaderTile { shifted };
        let none_key = if shifted {
            "play.faders.tile.shiftAction.none"
        } else {
            "play.faders.tile.action.none"
        };
        let mut path = Vec::new();
        if !find_item_path_by_key(&self.root, none_key, &mut path) {
            return;
        }
        let open_path = self.open_path_rows();
        let picker = path[..path.len() - 1]
            .iter()
            .fold(&mut *self.root, |node, index| &mut node.children[*index]);
        show_click_binding(picker, slot, action, bound_label);
        self.reopen_path_rows(&open_path.rows);
    }
}

/// Shows the active layer's behavior actions in the Tile Map Action and S+Action pickers, when
/// the tile type shows them.
pub(super) fn show_fader_tile_behavior_actions(
    root: &mut NativeMenuItem,
    layer_index: usize,
    items: &[NativeMenuItem],
) {
    let Some(tile_map) = root
        .children
        .iter_mut()
        .find(|item| item.label == PLAY_LABEL)
        .and_then(|play| {
            play.children
                .iter_mut()
                .find(|item| item.key.as_deref() == Some(FADERS_PAGE_KEY))
        })
        .and_then(|faders| {
            faders
                .children
                .iter_mut()
                .find(|item| item.key.as_deref() == Some(TILE_MAP_KEY))
        })
    else {
        return;
    };
    for shifted in [false, true] {
        let slot = ClickPickerSlot::FaderTile { shifted };
        if let Some(picker) = click_picker_mut(tile_map, slot) {
            show_click_behavior_actions(picker, slot, layer_index, items);
        }
    }
}
