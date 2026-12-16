use super::canonical::{bool_value, number_value, unsigned_value_range};
use super::Value;
use crate::native_runner::system_scalars::system_scalar;
use crate::native_runner::MAX_RETRIGGER_COUNT;

pub(super) fn walk_scalars(value: &Value, path: &str) -> Result<(), String> {
    if is_opaque_scalar_subtree(path) {
        return Ok(());
    }
    match value {
        Value::Object(object) => {
            for (key, value) in object {
                let next_path = format!("{path}.{key}");
                validate_scalar(key, value, &next_path)?;
                walk_scalars(value, &next_path)?;
            }
        }
        Value::Array(values) => {
            for (index, value) in values.iter().enumerate() {
                walk_scalars(value, &format!("{path}[{index}]"))?;
            }
        }
        _ => {}
    }
    Ok(())
}

fn is_opaque_scalar_subtree(path: &str) -> bool {
    [".savedState", ".params"]
        .iter()
        .any(|suffix| path.ends_with(suffix))
        || is_behavior_block(path)
}

/// A layer's settings block of one behavior, whose fields the behavior validates itself.
fn is_behavior_block(path: &str) -> bool {
    path.rsplit_once(".build.")
        .is_some_and(|(_, key)| crate::native_runner::behavior_settings::is_behavior_block(key))
}

fn validate_scalar(key: &str, value: &Value, path: &str) -> Result<(), String> {
    if matches!(key, "path" | "turnKey") && !matches!(value, Value::Null | Value::String(_)) {
        return Err(format!("{path} must be a string or null"));
    }
    if let Some((min, max)) = system_scalar(key).and_then(|scalar| scalar.range) {
        return unsigned_range(value, path, min as u64, max as u64);
    }
    match key {
        "revision" | "schemaVersion" => unsigned_value(value, path)?,
        "velocityScalePct" => unsigned_range(value, path, 0, 200)?,
        "swingA" | "swingB" => unsigned_range(value, path, 1, 7)?,
        "smoothingMs" => unsigned_value(value, path)?,
        "bpm" => number_value(value, path, 40.0, 240.0)?,
        "scanSections" => unsigned_range(value, path, 1, 8)?,
        "retriggerCount" => unsigned_range(value, path, 0, u64::from(MAX_RETRIGGER_COUNT))?,
        "gainPct" if path.ends_with(".sample.amp.gainPct") => unsigned_range(
            value,
            path,
            0,
            u64::from(crate::native_menu::SAMPLE_GAIN_MAX_PCT),
        )?,
        "depthPct" | "gainPct" | "velocitySensitivityPct" => unsigned_range(value, path, 0, 100)?,
        "channel" => unsigned_range(value, path, 0, 16)?,
        "selectedSlot" => unsigned_range(
            value,
            path,
            0,
            (platform_core::SAMPLE_SLOT_COUNT - 1) as u64,
        )?,
        "enabled"
        | "autoName"
        | "notePreview"
        | "triggerProbabilityNoteOffs"
        | "seeded"
        | "xInvert"
        | "yInvert"
        | "invert"
        | "showGridlines" => bool_value(value, path)?,
        "path" | "turnKey" => {}
        _ => {}
    }
    Ok(())
}

fn unsigned_value(value: &Value, path: &str) -> Result<(), String> {
    if value.as_u64().is_none() {
        return Err(format!("{path} must be an unsigned integer"));
    }
    Ok(())
}

fn unsigned_range(value: &Value, path: &str, min: u64, max: u64) -> Result<(), String> {
    unsigned_value_range(value, path, min, max)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn scalar_walk_is_opaque_only_at_dynamic_subtree_paths() {
        let opaque = json!({
            "revision": "owned",
            "enabled": "owned",
            "durationMs": "owned",
            "channel": "owned"
        });
        assert!(walk_scalars(&json!({ "params": opaque }), "configuration").is_ok());
        assert!(walk_scalars(&json!({ "revision": "broken" }), "configuration").is_err());
    }
}
