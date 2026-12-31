use super::*;

pub(crate) fn number_binding(
    key: &str,
    label: &str,
    min: i32,
    max: i32,
    step: i32,
) -> NativeParamBinding {
    NativeParamBinding {
        key: key.into(),
        label: Some(label.into()),
        kind: "number".into(),
        min: Some(min),
        max: Some(max),
        step: Some(step),
        user_min: None,
        user_max: None,
        options: vec![],
        invert: false,
    }
}

/// A plain numeric binding labelled with its own key and stepping by 1.
pub(crate) fn numeric_binding(key: &str, min: i32, max: i32) -> NativeParamBinding {
    number_binding(key, key, min, max, 1)
}

/// A plain numeric binding labelled with its own key.
pub(crate) fn fx_binding(key: &str, min: i32, max: i32, step: i32) -> NativeParamBinding {
    number_binding(key, key, min, max, step)
}

/// Instrument 1's mixer Volume.
pub(crate) fn volume_binding() -> NativeParamBinding {
    number_binding("instruments.0.mixer.volume", "Volume", 0, 100, 1)
}

/// A binding the menu offers, as its target keeps it.
pub(crate) fn stored_binding(mut binding: NativeParamBinding) -> NativeParamBinding {
    sanitize_binding_user_range(&mut binding);
    binding
}
