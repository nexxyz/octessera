use super::config_documents::system_document;
use super::{compose_system_patch_documents, ConfigDto, PreparedConfigPayload, Value};

/// Every patch load: the System of the runner's own `current` config with the patch document
/// whole, never merged.
pub(super) fn prepare_patch_payload(
    patch: Value,
    current: &Value,
) -> Result<PreparedConfigPayload, String> {
    let payload = compose_system_patch_documents(&system_document(current)?, &patch)?;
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
