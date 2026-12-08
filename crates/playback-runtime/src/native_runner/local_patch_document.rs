use super::{
    compose_local_system_patch_documents, split_local_system_patch_documents, ConfigDto,
    PreparedConfigPayload, Value,
};

/// Every patch load: the current System with the patch document whole, never merged.
pub(super) fn prepare_patch_payload(
    mut patch: Value,
    current: &Value,
) -> Result<PreparedConfigPayload, String> {
    super::random_streams::default_missing_seed_fields(&mut patch);
    let system = split_local_system_patch_documents(current)?.system;
    let payload = compose_local_system_patch_documents(&system, &patch)?;
    let envelope = ConfigDto::decode(&payload)?;
    Ok(PreparedConfigPayload {
        payload,
        envelope,
        source_revision: None,
    })
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod completeness_tests;
