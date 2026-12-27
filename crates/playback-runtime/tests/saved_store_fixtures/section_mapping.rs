use super::{assert_round_trips, read_json, released_stores};
use playback_runtime::{NativeRunner, NativeRunnerConfig};
use serde_json::{json, Value};

/// Where a patch saves a target, from `runtimeConfig`, and whether with its label.
const TARGETS: [(&str, bool); 7] = [
    ("/midiCcMappings/3/target", true),
    ("/faders/sliders/0/target", true),
    ("/faders/sliders/0/shiftTarget", true),
    ("/xy/x", true),
    ("/layers/0/paramMods/x/0", true),
    ("/auxBindings/aux1/turnKey", false),
    ("/faders/tiles/1/target", false),
];

/// Every released patch loads the section restart of a layer's saved Scan Axis as its Mapping, and
/// a target on that restart turns the Mapping; one on the other axis' goes.
#[test]
fn every_released_patch_loads_its_section_restarts_as_mapping() {
    for (system, patches) in released_stores() {
        for (path, scan_axis, restart) in patches.iter().flat_map(|path| {
            [
                ("rows", "x"),
                ("rows", "y"),
                ("columns", "x"),
                ("columns", "y"),
            ]
            .map(|(scan_axis, restart)| (path, scan_axis, restart))
        }) {
            let name = format!("{} {scan_axis} {restart}", path.display());
            let mut patch = read_json(path);
            let runtime = &mut patch["runtimeConfig"];
            let old_shape = runtime["layers"][2]["link"]["x"]["pitch"].is_object();
            for layer in runtime["layers"].as_array_mut().unwrap() {
                let link = &mut layer["link"];
                link["scanAxis"] = scan_axis.into();
                for axis in ["x", "y"] {
                    let on = (axis == restart).into();
                    if old_shape {
                        link[axis]["pitch"]["restartEachSection"] = on;
                    } else {
                        link["pitch"][format!("{axis}RestartEachSection")] = on;
                    }
                }
            }
            let key = if old_shape {
                format!("layers.2.link.{restart}.pitch.restartEachSection")
            } else {
                format!("layers.2.link.pitch.{restart}RestartEachSection")
            };
            let repeats = (scan_axis == "rows") == (restart == "x");
            for (pointer, labeled) in TARGETS {
                let mut patch = patch.clone();
                let target = match labeled {
                    true => json!({
                        "invert": true, "key": key, "kind": "bool", "label": "Restart",
                    }),
                    false => json!(key),
                };
                *patch["runtimeConfig"].pointer_mut(pointer).unwrap() = target;

                let full = playback_runtime::compose_system_patch_documents(&system, &patch)
                    .unwrap_or_else(|error| panic!("{name} {pointer}: {error}"));
                let saved = playback_runtime::split_system_patch_documents(&full).unwrap();
                assert_round_trips(&saved.system, &saved.patch, &name);

                let runtime = &saved.patch["runtimeConfig"];
                let mapping = if repeats { "repeat" } else { "continue" };
                for layer in runtime["layers"].as_array().unwrap() {
                    assert_eq!(layer["link"]["scanMapping"], mapping, "{name}");
                }
                let target = runtime.pointer(pointer).unwrap();
                if !repeats {
                    assert_eq!(*target, Value::Null, "{name} {pointer}");
                    continue;
                }
                let turned = if labeled { &target["key"] } else { target };
                assert_eq!(*turned, "layers.2.link.scanMapping", "{name} {pointer}");
                if labeled {
                    assert_eq!(target["invert"], true, "{name} {pointer}");
                }
                let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
                runner.apply_config_payload(full).unwrap();
            }
        }
    }
}
