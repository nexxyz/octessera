use super::*;

pub(crate) fn generated_desktop_default() -> Value {
    serde_json::from_str(include_str!(
        "../../../../../config/generated/desktop/default.json"
    ))
    .unwrap()
}

pub(crate) fn generated_pi_default() -> Value {
    serde_json::from_str(include_str!(
        "../../../../../config/generated/pi/default.json"
    ))
    .unwrap()
}
