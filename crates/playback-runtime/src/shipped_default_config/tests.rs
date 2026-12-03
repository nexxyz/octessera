use super::*;
use serde_json::json;

const BRIGHTNESS_RANGES: [(&str, i64, i64); 3] = [
    ("buttonBrightness", 0, 100),
    ("displayBrightness", 1, 16),
    ("gridBrightness", 0, 100),
];

fn base() -> Value {
    serde_json::from_str(BASE).unwrap()
}

fn brightness(config: &Value) -> Value {
    let runtime = &config["runtimeConfig"];
    json!([
        runtime["buttonBrightness"],
        runtime["displayBrightness"],
        runtime["gridBrightness"]
    ])
}

fn without_brightness(mut config: Value) -> Value {
    let runtime = config["runtimeConfig"].as_object_mut().unwrap();
    for (key, _, _) in BRIGHTNESS_RANGES {
        runtime.remove(key);
    }
    config
}

#[test]
fn platforms_differ_from_the_base_only_in_brightness() {
    assert_eq!(brightness(&base()), json!([35, 12, 25]));
    assert_eq!(brightness(&pi_default_config()), json!([35, 12, 25]));
    assert_eq!(brightness(&desktop_default_config()), json!([100, 16, 100]));
    for config in [pi_default_config(), desktop_default_config()] {
        assert_eq!(without_brightness(config), without_brightness(base()));
    }
}

#[test]
fn platform_overlays_hold_only_device_brightness_in_range() {
    for overlay in [DESKTOP_OVERLAY, PI_OVERLAY] {
        let overlay: Value = serde_json::from_str(overlay).unwrap();
        let top = overlay.as_object().unwrap();
        assert_eq!(top.keys().collect::<Vec<_>>(), ["runtimeConfig"]);
        let runtime = top["runtimeConfig"].as_object().unwrap();
        for (key, value) in runtime {
            let (_, min, max) = BRIGHTNESS_RANGES
                .iter()
                .find(|(allowed, _, _)| allowed == key)
                .unwrap_or_else(|| panic!("overlay key runtimeConfig.{key} is not device-local"));
            let value = value.as_i64().unwrap();
            assert!((*min..=*max).contains(&value), "{key} = {value}");
        }
    }
}

#[test]
fn overlay_merges_objects_and_replaces_everything_else() {
    let mut config = json!({"a": {"keep": 1, "set": 2, "list": [1, 2]}, "b": 3});
    merge(
        &mut config,
        json!({"a": {"set": 5, "list": [9], "new": true, "keep": null}, "b": {"x": 1}, "c": null}),
    );
    assert_eq!(
        config,
        json!({"a": {"keep": 1, "set": 5, "list": [9], "new": true}, "b": {"x": 1}})
    );
}
