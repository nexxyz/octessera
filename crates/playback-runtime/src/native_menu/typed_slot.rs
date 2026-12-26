//! The Load Defaults row every typed slot's page ends with.

use super::{action_item, NativeMenuAction, NativeMenuItem, TypedSlot};

pub(crate) fn defaults_item(prefix: &str, slot: TypedSlot) -> NativeMenuItem {
    action_item(
        "Load Defaults",
        format!("{prefix}.typeDefaults"),
        NativeMenuAction::TypeDefaults(slot),
    )
}
