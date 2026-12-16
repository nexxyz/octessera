//! The Defaults row every typed slot's page ends with.

use super::{action_item, NativeMenuAction, NativeMenuItem, TypedSlot};

pub(super) fn defaults_item(prefix: &str, slot: TypedSlot) -> NativeMenuItem {
    action_item(
        "Defaults",
        format!("{prefix}.typeDefaults"),
        NativeMenuAction::TypeDefaults(slot),
    )
}
