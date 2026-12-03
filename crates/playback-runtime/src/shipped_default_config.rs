//! The shipped default config: `config/defaults/base.json` with the platform's brightness overlay.

use serde_json::Value;

const BASE: &str = include_str!("../../../config/defaults/base.json");
const DESKTOP_OVERLAY: &str = include_str!("../../../config/defaults/desktop.json");
const PI_OVERLAY: &str = include_str!("../../../config/defaults/pi.json");

pub fn desktop_default_config() -> Value {
    with_overlay(DESKTOP_OVERLAY)
}

pub fn pi_default_config() -> Value {
    with_overlay(PI_OVERLAY)
}

fn with_overlay(overlay: &str) -> Value {
    let mut config: Value =
        serde_json::from_str(BASE).expect("checked-in base default config is valid JSON");
    let overlay: Value =
        serde_json::from_str(overlay).expect("checked-in platform overlay is valid JSON");
    merge(&mut config, overlay);
    config
}

fn merge(target: &mut Value, overlay: Value) {
    match (target, overlay) {
        (_, Value::Null) => {}
        (Value::Object(target), Value::Object(overlay)) => {
            for (key, value) in overlay {
                match target.get_mut(&key) {
                    Some(slot) => merge(slot, value),
                    None if value.is_null() => {}
                    None => {
                        target.insert(key, value);
                    }
                }
            }
        }
        (target, overlay) => *target = overlay,
    }
}

#[cfg(test)]
mod tests;
