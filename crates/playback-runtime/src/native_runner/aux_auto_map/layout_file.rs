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
