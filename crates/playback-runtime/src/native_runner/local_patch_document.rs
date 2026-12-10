use super::config_documents::system_document;
use super::system_persistence::SystemPersistenceState;
use super::{
    compose_system_patch_documents, ConfigDto, NativeRunner, PreparedConfigPayload, Value,
};

/// Every patch load: the System of the runner's own `current` config with the patch document
/// whole, never merged.
pub(super) fn prepare_patch_payload(
    patch: Value,
    current: &Value,
) -> Result<PreparedConfigPayload, String> {
    prepare_patch_on_system(&patch, &system_document(current)?)
}

fn prepare_patch_on_system(patch: &Value, system: &Value) -> Result<PreparedConfigPayload, String> {
    let payload = compose_system_patch_documents(system, patch)?;
    let envelope = ConfigDto::decode(&payload)?;
    Ok(PreparedConfigPayload {
        payload,
        envelope,
        source_revision: None,
    })
}

/// A patch prepared before its load, with the patch and System document it was prepared from.
pub(super) struct PreparedPatchLoad {
    patch: Value,
    system: Value,
    prepared: PreparedConfigPayload,
}

impl NativeRunner {
    /// Prepares `patch` on this runner's System and keeps it for the load that follows.
    pub(super) fn prepare_patch_load(&mut self, patch: &Value) -> Result<(), String> {
        self.prepared_patch_load = None;
        let system = SystemPersistenceState::system_document(self)?;
        let prepared = prepare_patch_on_system(patch, &system)?;
        self.prepared_patch_load = Some(PreparedPatchLoad {
            patch: patch.clone(),
            system,
            prepared,
        });
        Ok(())
    }

    /// `patch` prepared on this runner's System, with that System document: the kept preparation
    /// when it was made from this same patch and System, otherwise a fresh one.
    pub(super) fn take_prepared_patch_load(
        &mut self,
        patch: Value,
    ) -> Result<(PreparedConfigPayload, Value), String> {
        let system = SystemPersistenceState::system_document(self)?;
        let prepared = match self.prepared_patch_load.take() {
            Some(load) if load.patch == patch && load.system == system => load.prepared,
            _ => prepare_patch_on_system(&patch, &system)?,
        };
        Ok((prepared, system))
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod completeness_tests;

#[cfg(test)]
mod prepared_load_tests;
