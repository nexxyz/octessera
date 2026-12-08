use super::*;

pub(super) fn native_factory_payload() -> Value {
    serde_json::from_str(include_str!("../../../../config/defaults/base.json"))
        .expect("checked-in base default config is valid JSON")
}

/// The Factory Patch: the shipped config's patch half, its missing instrument blocks at their
/// defaults.
pub(super) fn factory_patch_document() -> Result<Value, String> {
    patch_document_from_full_config(native_factory_payload())
}
