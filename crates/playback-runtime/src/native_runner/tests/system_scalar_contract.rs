use super::*;
use crate::native_menu::NativeMenuValue;
use crate::native_runner::config_document_presence::require_full_runtime_presence;
use std::collections::BTreeSet;

type SavedRange = Option<(i64, i64)>;

/// Each system scalar: saved key and saved and menu range (`None` for switches and choices).
const SYSTEM_SCALAR_CONTRACT: &[(&str, SavedRange)] = &[
    ("masterVolume", Some((0, 100))),
    ("ghostTiles", None),
    ("auxAutoHints", None),
    ("auxManualHints", None),
    ("numericDisplayMode", None),
    ("mainFont", None),
    ("smallFont", None),
    ("homeVisual", None),
    ("perfViewOnBack", None),
    ("perfViewAtBoot", None),
    ("dimTimerSeconds", Some((0, 600))),
    ("screenSleepSeconds", Some((0, 600))),
    ("displayBrightness", Some((1, 16))),
    ("gridBrightness", Some((10, 100))),
    ("buttonBrightness", Some((10, 100))),
    ("autoSaveDefault", None),
    ("rollingBackups", None),
    ("auxAutoMapEnabled", None),
    ("auxPriority", None),
];

const PORTABLE_RUNTIME_KEYS: &[&str] = &[
    "activeBehavior",
    "activeLayerIndex",
    "auxBindings",
    "faders",
    "instruments",
    "layers",
    "linkLfos",
    "midiCcMappings",
    "mixer",
    "playFx",
    "playMode",
    "randomSeed",
    "bendGlideMs",
    "launchAt",
    "shiftAuxBindings",
    "transport",
    "xy",
    "xyRelease",
];

#[test]
fn system_scalars_keep_their_saved_keys_and_ranges_and_take_no_aux_turn() {
    let payload = crate::desktop_default_config();
    let runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    for (key, range) in SYSTEM_SCALAR_CONTRACT {
        let mut missing = payload["runtimeConfig"].clone();
        missing.as_object_mut().unwrap().remove(*key);
        assert_eq!(
            require_full_runtime_presence(&missing, "runtime").unwrap_err(),
            format!("runtime.{key} is required")
        );
        assert!(!supported_aux_turn_key(key), "{key} Aux turn");
        let Some((min, max)) = range else {
            continue;
        };
        for (value, accepted) in [
            (*min, true),
            (*max, true),
            (min - 1, false),
            (max + 1, false),
        ] {
            let mut edited = payload.clone();
            edited["runtimeConfig"][*key] = json!(value);
            assert_eq!(
                validate_config_payload(&edited).is_ok(),
                accepted,
                "{key} = {value}"
            );
        }
        let item = runner.menu.item_for_key(key).unwrap();
        let NativeMenuValue::Number {
            min: menu_min,
            max: menu_max,
            ..
        } = item.value
        else {
            panic!("{key} is not a number row");
        };
        assert_eq!((i64::from(menu_min), i64::from(menu_max)), (*min, *max));
    }
}

#[test]
fn portable_runtime_keeps_only_the_patch_keys() {
    let payload = crate::desktop_default_config();
    let portable = RuntimeConfigDto::from_value(&payload["runtimeConfig"])
        .unwrap()
        .portable_value()
        .unwrap();
    let keys = portable
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect::<BTreeSet<_>>();
    assert_eq!(keys, PORTABLE_RUNTIME_KEYS.iter().copied().collect());
}

#[test]
fn timer_and_brightness_edits_stop_at_the_menu_range() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    for key in ["dimTimerSeconds", "screenSleepSeconds", "gridBrightness"] {
        for _ in 0..80 {
            runner.edit_menu_key(key, 1).unwrap();
        }
    }
    let ui = &runner.display.ui;
    assert_eq!(
        (
            ui.dim_timer_seconds,
            ui.screen_sleep_seconds,
            ui.grid_brightness
        ),
        (600, 600, 100)
    );
}

#[test]
fn brightness_selectors_report_the_scalar_table_range_at_both_ends() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    for (delta, display, button) in [(80, 16, 100), (-80, 1, 10)] {
        runner.edit_menu_key("displayBrightness", delta).unwrap();
        runner.edit_menu_key("buttonBrightness", delta).unwrap();
        assert_eq!(runner.menu.selected_display_brightness(), Some(display));
        assert_eq!(runner.menu.selected_button_brightness(), Some(button));
    }
}

#[test]
fn loaded_led_brightness_is_clamped_to_the_scalar_table_range() {
    let mut runtime = crate::desktop_default_config()["runtimeConfig"].clone();
    runtime["gridBrightness"] = json!(3);
    runtime["buttonBrightness"] = json!(0);
    runtime["displayBrightness"] = json!(0);
    let dto = RuntimeConfigDto::from_value(&runtime).unwrap();
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.apply_display_payload(&dto);
    let ui = &runner.display.ui;
    assert_eq!(
        (
            ui.grid_brightness,
            ui.button_brightness,
            ui.display_brightness
        ),
        (10, 10, 1)
    );
}
