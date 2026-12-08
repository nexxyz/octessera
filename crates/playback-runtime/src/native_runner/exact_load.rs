//! A load takes nothing it was not given: a key the loaded document leaves out would otherwise
//! take a default nobody saved.

use super::config_documents::system_document;
use super::{portable_patch_projection, NativeRunner, Value};

/// A behavior's own data, which its engine restores with its own defaults and a lenient load
/// reports when it can't read a field, and an effect's params, each at its effect's default when
/// left out.
const OWNER_DEFAULTED: &[&str] = &[
    "behaviorConfig",
    "behaviorConfigHistory",
    "savedState",
    "params",
];

impl NativeRunner {
    /// Refuses a candidate whose patch or System holds a key the `prepared` config it loaded
    /// leaves out.
    pub(super) fn require_loaded_exactly(&self, prepared: &Value) -> Result<(), String> {
        let config = self.config_payload();
        let expected = portable_patch_projection(prepared)?;
        let loaded = portable_patch_projection(&config)?;
        if let Some(path) = first_unsaved_key(&expected, &loaded, "patch") {
            return Err(format!("the loaded patch leaves out {path}"));
        }
        let expected = system_document(prepared)?;
        if let Some(path) = first_unsaved_key(&expected, &system_document(&config)?, "system") {
            return Err(format!("the loaded System leaves out {path}"));
        }
        Ok(())
    }
}

/// The path of the first key or array item `loaded` holds that `expected` leaves out, outside
/// `OWNER_DEFAULTED` data.
fn first_unsaved_key(expected: &Value, loaded: &Value, path: &str) -> Option<String> {
    match (expected, loaded) {
        (Value::Object(expected), Value::Object(loaded)) => loaded
            .iter()
            .filter(|(key, _)| !OWNER_DEFAULTED.contains(&key.as_str()))
            .find_map(|(key, loaded)| match expected.get(key) {
                None => Some(format!("{path}.{key}")),
                Some(expected) => first_unsaved_key(expected, loaded, &format!("{path}.{key}")),
            }),
        (Value::Array(expected), Value::Array(loaded)) => {
            loaded
                .iter()
                .enumerate()
                .find_map(|(index, loaded)| match expected.get(index) {
                    None => Some(format!("{path}[{index}]")),
                    Some(expected) => {
                        first_unsaved_key(expected, loaded, &format!("{path}[{index}]"))
                    }
                })
        }
        _ => None,
    }
}
