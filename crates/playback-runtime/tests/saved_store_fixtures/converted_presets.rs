//! Library presets saved by the released versions on purpose with what later versions renamed or
//! dropped: `MT_Pitch` and `MT_Moved` by 0.9.8, `MT_Restart` by 0.10.0.
use super::read_json;
use playback_runtime::{NativeRunner, NativeRunnerConfig};
use serde_json::{json, Value};
use std::path::Path;

/// `runtimeConfig` pointers and the value each loads with.
type Expected = Vec<(&'static str, Value)>;

fn mapping_target(layer: usize) -> Value {
    json!({
        "invert": false,
        "key": format!("layers.{layer}.link.scanMapping"),
        "kind": "enum",
        "label": "Mapping",
        "options": ["continue", "repeat"],
    })
}

fn clear_grid(layer: usize) -> Value {
    json!({ "kind": "behavior_action", "actionType": "clearGrid", "layer": layer })
}

fn restart_layer(layer: usize) -> Value {
    json!({ "kind": "restart_layer", "layer": layer })
}

fn converted_presets() -> [(&'static str, Expected); 3] {
    [
        (
            "v0.9.8/patches/MT_Pitch.json",
            vec![
                ("/xy/y", mapping_target(1)),
                ("/shiftAuxBindings/aux1", Value::Null),
                ("/layers/1/link/scanMapping", json!("repeat")),
                ("/layers/3/link/scanMapping", json!("continue")),
            ],
        ),
        (
            "v0.9.8/patches/MT_Moved.json",
            vec![
                ("/xy/x", mapping_target(2)),
                ("/xy/y", Value::Null),
                ("/auxBindings/aux1/turnKey", Value::Null),
                ("/auxBindings/aux1/pressAction", clear_grid(5)),
                ("/auxBindings/aux2", Value::Null),
                (
                    "/shiftAuxBindings/aux1/turnKey",
                    json!("layers.2.link.scanMapping"),
                ),
                ("/shiftAuxBindings/aux2/turnKey", Value::Null),
                ("/shiftAuxBindings/aux2/pressAction", restart_layer(5)),
                ("/shiftAuxBindings/aux3/pressAction", clear_grid(4)),
                ("/midiCcMappings/0/target", Value::Null),
                ("/faders/sliders/0/target", Value::Null),
                ("/faders/sliders/0/shiftTarget", Value::Null),
                ("/faders/tiles/3/action", clear_grid(6)),
                ("/faders/tiles/3/shiftAction", restart_layer(6)),
                ("/faders/tiles/4/target", json!("layers.2.link.scanMapping")),
                ("/faders/tiles/5/target", Value::Null),
                ("/layers/0/paramMods/x/0", Value::Null),
                ("/layers/3/paramMods/y/1", Value::Null),
                ("/layers/2/link/scanMapping", json!("repeat")),
                ("/layers/3/link/scanMapping", json!("repeat")),
                ("/layers/3/build/stepRate", json!("1/16")),
                ("/layers/4/build/stepRate", json!("1/8")),
                ("/layers/0/link/pitch/tileStamp", json!({ "note": 120 })),
                ("/layers/0/link/pitch/noteStamps/26", json!({ "note": 120 })),
                ("/layers/0/link/pitch/noteStamps/53", json!({ "note": 120 })),
            ],
        ),
        (
            "v0.10.0/patches/MT_Restart.json",
            vec![
                ("/auxBindings/aux1/pressAction", restart_layer(4)),
                (
                    "/auxBindings/aux1/turnKey",
                    json!("layers.4.link.scanMapping"),
                ),
                ("/faders/sliders/0/target", mapping_target(4)),
                ("/faders/sliders/0/shiftTarget", Value::Null),
                ("/faders/tiles/5/action", restart_layer(4)),
                ("/layers/2/paramMods/intensity/0", mapping_target(2)),
                ("/layers/2/paramMods/intensity/1", Value::Null),
                ("/layers/4/paramMods/y/1", mapping_target(4)),
                ("/layers/2/link/scanMapping", json!("repeat")),
                ("/layers/3/link/scanMapping", json!("continue")),
                ("/layers/4/link/scanMapping", json!("repeat")),
                ("/layers/0/build/stepRate", json!("1/16")),
                ("/layers/1/build/stepRate", json!("1/8")),
                ("/layers/3/build/stepRate", json!("1/16")),
                ("/layers/4/build/stepRate", json!("1/16")),
            ],
        ),
    ]
}

/// Each preset loads with its renamed rows, clicks and settings under their names of today and
/// without the dropped ones (an Aux encoder with neither turn nor click is saved as null), and
/// saving and loading it again changes nothing.
#[test]
fn a_released_preset_with_moved_rows_loads_converted_and_saves_the_same_again() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/saved_stores");
    for (preset, expected) in converted_presets() {
        let path = root.join(preset);
        let system = read_json(&path.parent().unwrap().with_file_name("system.json"));
        let saved_by = |patch: &Value| {
            let full = playback_runtime::compose_system_patch_documents(&system, patch)
                .unwrap_or_else(|error| panic!("{preset}: {error}"));
            let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
            runner.apply_config_payload(full).unwrap();
            runner
                .capture_config_snapshot()
                .into_local_patch_payload()
                .unwrap()
        };
        let saved = saved_by(&read_json(&path));
        for (pointer, value) in expected {
            let loaded = saved["runtimeConfig"]
                .pointer(pointer)
                .unwrap_or_else(|| panic!("{preset} has no {pointer}"));
            assert_eq!(*loaded, value, "{preset} {pointer}");
        }
        assert_eq!(saved_by(&saved), saved, "{preset}");
    }
}
