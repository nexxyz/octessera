//! The auto-map layouts of the behaviors and the FX slot types, read from
//! `resources/aux-auto-map.json`: each type's Aux entries in priority order. A behavior's follow
//! its Step Rate turn on Aux 1.
use super::super::aux_auto_map::{
    AuxBindingSource, ResolvedAuxPress, ResolvedAuxSlot, ResolvedAuxTurn,
};
use crate::native_menu::NativeMenuAction;
use serde::Deserialize;
use std::collections::BTreeMap;
use std::sync::OnceLock;

const AUX_LAYOUTS_JSON: &str = include_str!("../../../../../resources/aux-auto-map.json");

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(in crate::native_runner) struct AuxLayouts {
    pub(super) behaviors: BTreeMap<String, Vec<AuxLayoutEntry>>,
    pub(super) fx: BTreeMap<String, Vec<AuxLayoutEntry>>,
}

/// What one Aux turns, a settings row of the type, and clicks, a behavior action.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct AuxLayoutEntry {
    turn: Option<LayoutTurn>,
    click: Option<LayoutClick>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct LayoutTurn {
    row: String,
    label: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct LayoutClick {
    action: String,
    label: String,
}

/// The layouts, parsed once, when the startup runner is built, so no frame or turn waits for it.
pub(in crate::native_runner) fn aux_layouts() -> &'static AuxLayouts {
    static LAYOUTS: OnceLock<AuxLayouts> = OnceLock::new();
    LAYOUTS.get_or_init(|| serde_json::from_str(AUX_LAYOUTS_JSON).expect("valid Aux layouts"))
}

impl AuxLayoutEntry {
    /// The entry as an auto-map slot, `key` giving the menu key of its row.
    pub(super) fn resolve(&'static self, key: impl Fn(&'static str) -> String) -> ResolvedAuxSlot {
        let source = |filled| {
            if filled {
                AuxBindingSource::Auto
            } else {
                AuxBindingSource::None
            }
        };
        ResolvedAuxSlot {
            turn_source: source(self.turn.is_some()),
            press_source: source(self.click.is_some()),
            turn: self.turn.as_ref().map(|turn| ResolvedAuxTurn {
                key: key(&turn.row),
                label: turn.label.clone(),
            }),
            press: self.click.as_ref().map(|click| ResolvedAuxPress {
                action: NativeMenuAction::BehaviorAction(click.action.clone()),
                label: click.label.clone(),
            }),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::behavior_settings::behavior_setting_kind;
    use super::super::super::fx_param_specs::fx_type_has_field;
    use super::super::super::Value;
    use super::*;
    use crate::native_menu::{FX_BUS_SLOT_OPTIONS, GLOBAL_FX_SLOT_OPTIONS};
    use crate::native_runner::aux_auto_map::AUX_AUTO_MAP_SLOTS;

    #[test]
    fn every_behavior_layout_names_rows_and_actions_the_behavior_has() {
        for (id, layout) in &aux_layouts().behaviors {
            let behavior = platform_core::get_native_behavior(id).expect(id);
            assert!(layout.len() < AUX_AUTO_MAP_SLOTS, "{id}");
            let state = behavior.init(Value::Null).unwrap();
            let menu = behavior.config_menu(&state).unwrap().unwrap_or_default();
            for entry in layout {
                assert!(entry.turn.is_some() || entry.click.is_some(), "{id}");
                if let Some(LayoutTurn { row, .. }) = &entry.turn {
                    assert!(behavior_setting_kind(id, row).is_some(), "{id} {row}");
                }
                if let Some(LayoutClick { action, .. }) = &entry.click {
                    let runs = menu.iter().any(|item| {
                        item.item_type == platform_core::BehaviorConfigItemType::Action
                            && item.key == *action
                            && item.shown_while.is_none()
                    });
                    assert!(runs, "{id} {action}");
                }
            }
        }
    }

    #[test]
    fn every_fx_type_has_a_layout_of_rows_it_has() {
        let layouts = &aux_layouts().fx;
        for (fx_type, layout) in layouts {
            assert!(FX_BUS_SLOT_OPTIONS.contains(&fx_type.as_str()), "{fx_type}");
            assert!(layout.len() <= AUX_AUTO_MAP_SLOTS, "{fx_type}");
            for entry in layout {
                assert!(entry.click.is_none(), "{fx_type}");
                let row = &entry.turn.as_ref().expect(fx_type).row;
                assert!(fx_type_has_field(fx_type, row), "{fx_type} {row}");
            }
        }
        for fx_type in FX_BUS_SLOT_OPTIONS.iter().chain(GLOBAL_FX_SLOT_OPTIONS) {
            assert!(
                *fx_type == "none" || layouts.contains_key(*fx_type),
                "{fx_type}"
            );
        }
    }
}
