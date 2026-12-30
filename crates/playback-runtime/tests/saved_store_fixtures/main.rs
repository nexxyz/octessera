use playback_runtime::{
    CoreRunner, HostMessage, NativeRunner, NativeRunnerConfig, RunnerMessage, RuntimeStoreResult,
};
use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};

mod section_mapping;

fn read_json(path: &Path) -> Value {
    serde_json::from_str(&fs::read_to_string(path).unwrap()).unwrap()
}

fn assert_round_trips(system: &Value, patch: &Value, name: &str) {
    let full = playback_runtime::compose_system_patch_documents(system, patch)
        .unwrap_or_else(|error| panic!("{name}: {error}"));
    let split = playback_runtime::split_system_patch_documents(&full)
        .unwrap_or_else(|error| panic!("{name}: {error}"));
    assert_eq!(&split.system, system, "{name}: system");
    assert_eq!(&split.patch, patch, "{name}: patch");
}

/// Every released store's System and patch paths, its default patch first.
fn released_stores() -> Vec<(Value, Vec<PathBuf>)> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/saved_stores");
    let stores: Vec<_> = fs::read_dir(&root)
        .unwrap()
        .map(|version| {
            let version = version.unwrap().path();
            let mut patches = vec![version.join("default.patch.json")];
            if let Ok(presets) = fs::read_dir(version.join("patches")) {
                patches.extend(presets.map(|preset| preset.unwrap().path()).filter(|path| {
                    path.extension()
                        .is_some_and(|extension| extension == "json")
                }));
            }
            (read_json(&version.join("system.json")), patches)
        })
        .collect();
    assert!(
        !stores.is_empty(),
        "no saved stores under {}",
        root.display()
    );
    stores
}

/// Every released store loads, its default patch and its Library presets, its System unchanged
/// but for the CPU Guard (then Polyphony) System took over from the patch in 0.9.4 and the retired
/// Clock In and Notes Thru, and saves documents in the current schema: a 0.8.15 patch moves its Link rows' Delay and Retrig into Delay Stamps and its
/// rows and targets to the renamed and moved menu rows on the way.
#[test]
fn every_released_store_loads() {
    for (system, patches) in released_stores() {
        let mut loaded_system = system.clone();
        loaded_system["runtimeConfig"]["sound"]
            .as_object_mut()
            .unwrap()
            .entry("voiceStealingMode")
            .or_insert("auto-balanced".into());
        let midi = loaded_system["runtimeConfig"]["midi"]
            .as_object_mut()
            .unwrap();
        midi.remove("clockInEnabled");
        midi.remove("notesThru");
        for path in patches {
            let name = path.display().to_string();
            let patch = read_json(&path);
            let full = playback_runtime::compose_system_patch_documents(&system, &patch)
                .unwrap_or_else(|error| panic!("{name}: {error}"));
            let saved = playback_runtime::split_system_patch_documents(&full)
                .unwrap_or_else(|error| panic!("{name}: {error}"));
            assert_eq!(saved.system, loaded_system, "{name}: system");
            assert_round_trips(&saved.system, &saved.patch, &name);
        }
    }
}

/// The toast slides in over wall-clock time, so a snapshot's animation frame depends on how long
/// the load took; its text and everything else in the snapshot stay.
fn without_toast_animation(mut messages: Vec<RunnerMessage>) -> Vec<RunnerMessage> {
    for message in &mut messages {
        if let RunnerMessage::Snapshot { snapshot } = message {
            snapshot.as_object_mut().unwrap().remove("oledAnimation");
        }
    }
    messages
}

/// A released patch loads to the same state and messages whether the drain before its load
/// prepared it or the load prepares it itself.
#[test]
fn every_released_patch_loads_the_same_with_or_without_the_drain() {
    for (system, patches) in released_stores() {
        let full =
            playback_runtime::compose_system_patch_documents(&system, &read_json(&patches[0]))
                .unwrap();
        let [mut drained, mut direct] = [(); 2].map(|_| {
            let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
            runner.skip_startup_splash();
            runner.apply_config_payload(full.clone()).unwrap();
            runner.messages_with_snapshot().unwrap();
            runner
        });
        for path in patches {
            let name = path.display().to_string();
            let load = || HostMessage::RuntimeResult {
                result: RuntimeStoreResult::LoadPresetResult {
                    name: "Fixture".into(),
                    payload: Some(read_json(&path)),
                },
            };
            drained.drain_before_config_load(&load());
            let drained_messages = without_toast_animation(drained.send(load()).unwrap());
            let direct_messages = without_toast_animation(direct.send(load()).unwrap());
            assert!(
                format!("{drained_messages:?}").contains("Loaded Fixture"),
                "{name}"
            );
            assert_eq!(
                format!("{drained_messages:?}"),
                format!("{direct_messages:?}"),
                "{name}"
            );
            assert_eq!(
                drained.capture_config_snapshot().into_local_patch_payload(),
                direct.capture_config_snapshot().into_local_patch_payload(),
                "{name}"
            );
        }
    }
}

/// Every full config kept in the repository is already in the current schema: it splits into
/// documents that load back unchanged, with no added or retired key to fill in or drop.
#[test]
fn every_in_repo_config_is_in_the_current_schema() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let scenario =
        read_json(&root.join("apps/desktop/src-tauri/tests/e2e/fixtures/scenario_patch.json"));
    for (name, full) in [
        ("pi defaults", playback_runtime::pi_default_config()),
        (
            "desktop defaults",
            playback_runtime::desktop_default_config(),
        ),
        ("e2e scenario patch", scenario),
    ] {
        let documents = playback_runtime::split_system_patch_documents(&full)
            .unwrap_or_else(|error| panic!("{name}: {error}"));
        assert_round_trips(&documents.system, &documents.patch, name);
    }
}

/// Every layer of every released patch, saved before Intensity existed, loads with its Link
/// Intensity at Amount 100 and Offset 0, the Velocity lane on from 0 to 127 and the other lanes
/// and both Slots off, so its tiles play as loud as they did.
#[test]
fn every_released_patch_loads_with_the_default_intensity() {
    let lane = |enabled, from, to| serde_json::json!({ "enabled": enabled, "from": from, "to": to, "curve": "linear" });
    let intensity = serde_json::json!({
        "amountPct": 100,
        "offset": 0,
        "velocity": lane(true, 0, 127),
        "filterCutoff": lane(false, 20, 127),
        "filterResonance": lane(false, 10, 90),
        "bend": lane(false, 32, 96),
    });
    for (system, patches) in released_stores() {
        for path in patches {
            let name = path.display().to_string();
            let full = playback_runtime::compose_system_patch_documents(&system, &read_json(&path))
                .unwrap_or_else(|error| panic!("{name}: {error}"));
            let layers = full["runtimeConfig"]["layers"].as_array().unwrap();
            assert_eq!(layers.len(), 8, "{name}");
            for layer in layers {
                assert_eq!(layer["link"]["intensity"], intensity, "{name}");
                assert_eq!(
                    layer["paramMods"]["intensity"],
                    serde_json::json!([null, null]),
                    "{name}"
                );
            }
        }
    }
}

/// Twinkle kept its own Reseed Stars: every released default patch's Aux 3 click and first Faders
/// tile load still bound to it on L5.
#[test]
fn every_released_default_patch_keeps_its_reseed_stars_clicks() {
    let reseed =
        serde_json::json!({ "kind": "behavior_action", "actionType": "reseedStars", "layer": 4 });
    for (system, patches) in released_stores() {
        let name = patches[0].display().to_string();
        let full =
            playback_runtime::compose_system_patch_documents(&system, &read_json(&patches[0]))
                .unwrap_or_else(|error| panic!("{name}: {error}"));
        let runtime = &playback_runtime::split_system_patch_documents(&full)
            .unwrap()
            .patch["runtimeConfig"];
        assert_eq!(
            runtime["auxBindings"]["aux3"]["pressAction"], reseed,
            "{name}"
        );
        assert_eq!(runtime["faders"]["tiles"][0]["action"], reseed, "{name}");
    }
}

/// A released patch whose clicks are bound to the Build actions 0.9.6 dropped, as the layer's
/// Reset does the same, loads them unbound: a Reset wipes more than they did and asks first.
#[test]
fn a_released_patch_loads_clicks_on_dropped_actions_unbound() {
    let (system, patches) = released_stores().pop().unwrap();
    let dropped = [
        "reseedEcosystem",
        "seedFlock",
        "resetOrbit",
        "resetBlobs",
        "restartMaze",
        "resetTerrain",
    ];
    for (layer, action_type) in dropped.into_iter().enumerate() {
        let mut patch = read_json(&patches[0]);
        patch["runtimeConfig"]["auxBindings"]["aux1"]["pressAction"] = serde_json::json!({ "kind": "behavior_action", "actionType": action_type, "layer": layer });
        let full = playback_runtime::compose_system_patch_documents(&system, &patch)
            .unwrap_or_else(|error| panic!("{action_type}: {error}"));
        let saved = playback_runtime::split_system_patch_documents(&full)
            .unwrap()
            .patch;
        assert_eq!(
            saved["runtimeConfig"]["auxBindings"]["aux1"]["pressAction"],
            serde_json::Value::Null,
            "{action_type}"
        );
    }
}

/// A released patch's target on its bus Delay's Time Note (CC In, Fader, XY or Aux; no LFO takes
/// it) survives 0.9.6's move of Time Note from a choice of note names to a note index: the target
/// steps through the indexes, and the Delay keeps its note.
#[test]
fn a_released_patch_keeps_its_targets_on_a_delay_time_note() {
    let (system, patches) = released_stores().pop().unwrap();
    let notes = [
        "1/32T", "1/32", "1/16T", "1/16", "1/8T", "1/8", "1/4T", "1/4", "1/2T", "1/2", "1/1T",
        "1/1",
    ];
    let old_key = "mixer.buses.0.slot1.params.timeNote";
    let key = "mixer.buses.0.slot1.delay.timeNote";
    let target = serde_json::json!({
        "invert": false, "key": old_key, "kind": "enum", "label": "Time Note", "options": notes,
    });
    let expected = serde_json::json!({
        "invert": false, "key": key, "kind": "number", "label": "Time Note",
        "max": 11, "min": 0, "step": 1,
    });
    for path in [
        &["midiCcMappings", "3", "target"][..],
        &["faders", "sliders", "0", "target"],
        &["xy", "x"],
        &["auxBindings", "aux1", "turnKey"],
    ] {
        let pointer = format!("/runtimeConfig/{}", path.join("/"));
        let (old, new) = if path[0] == "auxBindings" {
            (old_key.into(), key.into())
        } else {
            (target.clone(), expected.clone())
        };
        let mut patch = read_json(&patches[0]);
        assert_eq!(
            patch["runtimeConfig"]["mixer"]["buses"][0]["slot1"]["type"],
            "delay"
        );
        *patch.pointer_mut(&pointer).unwrap() = old;

        let full = playback_runtime::compose_system_patch_documents(&system, &patch)
            .unwrap_or_else(|error| panic!("{pointer}: {error}"));
        let saved = playback_runtime::split_system_patch_documents(&full)
            .unwrap()
            .patch;

        let delay = &saved["runtimeConfig"]["mixer"]["buses"][0]["slot1"]["delay"];
        assert_eq!(
            (&delay["timeMode"], &delay["timeNote"]),
            (&1.into(), &5.into())
        );
        assert_eq!(saved.pointer(&pointer), Some(&new), "{pointer}");
        let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
        runner.apply_config_payload(full).unwrap();
    }
}

/// A released patch in Stamp mode loads with its stamped notes but without the levels a tile's
/// intensity replaced in 0.10.0, and every target on the layer's Tile Level or one of its Vel Levels
/// loads with none.
#[test]
fn a_released_patch_loads_its_note_stamps_without_levels() {
    for key in [
        "layers.0.link.pitch.velocityLevels.high",
        "layers.0.link.pitch.tile.level",
    ] {
        assert_loads_without_levels(key);
    }
}

fn assert_loads_without_levels(key: &str) {
    let (system, patches) = released_stores().pop().unwrap();
    let mut patch = read_json(&patches[0]);
    let runtime = &mut patch["runtimeConfig"];
    let pitch = &mut runtime["layers"][0]["link"]["pitch"];
    pitch["mode"] = "stamp".into();
    pitch["tileStamp"] = serde_json::json!({ "note": 72, "level": "medium" });
    pitch["velocityLevels"] = serde_json::json!({ "high": 110, "medium": 70, "low": 30 });
    pitch["noteStamps"][3] = serde_json::json!({ "note": 64, "level": "high" });
    pitch["noteStamps"][9] = serde_json::json!({ "note": 50, "level": null });
    let target = serde_json::json!({
        "invert": false, "key": key, "kind": "number", "label": "High",
        "max": 127, "min": 1, "step": 1,
    });
    runtime["layers"][0]["paramMods"]["intensity"] = serde_json::json!([null, null]);
    let labeled = [
        "/midiCcMappings/3/target",
        "/faders/sliders/0/target",
        "/faders/sliders/0/shiftTarget",
        "/linkLfos/0/target",
        "/xy/x",
        "/xy/y",
        "/layers/0/paramMods/x/0",
        "/layers/0/paramMods/y/1",
        "/layers/0/paramMods/intensity/0",
    ];
    let bare = [
        "/auxBindings/aux1/turnKey",
        "/shiftAuxBindings/aux2/turnKey",
        "/faders/tiles/1/target",
    ];
    for pointer in labeled {
        *runtime.pointer_mut(pointer).unwrap() = target.clone();
    }
    for pointer in bare {
        *runtime.pointer_mut(pointer).unwrap() = key.into();
    }

    let full = playback_runtime::compose_system_patch_documents(&system, &patch).unwrap();
    let saved = playback_runtime::split_system_patch_documents(&full)
        .unwrap()
        .patch;

    let runtime = &saved["runtimeConfig"];
    let pitch = &runtime["layers"][0]["link"]["pitch"];
    assert_eq!(pitch["mode"], "stamp");
    assert_eq!(pitch["tileStamp"], serde_json::json!({ "note": 72 }));
    assert_eq!(pitch["noteStamps"][3], serde_json::json!({ "note": 64 }));
    assert_eq!(pitch["noteStamps"][9], serde_json::json!({ "note": 50 }));
    for layer in runtime["layers"].as_array().unwrap() {
        assert!(layer["link"]["pitch"].get("velocityLevels").is_none());
    }
    for pointer in labeled.iter().chain(&bare) {
        assert_eq!(runtime.pointer(pointer), Some(&Value::Null), "{pointer}");
    }
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.apply_config_payload(full).unwrap();
}

/// The patch of the previous release, 0.10.0, loads with every value it saved but the ones renamed
/// since: a behavior's own clear click is Clear Grid, a layer's Reset click is Restart Layer, the
/// section restarts are Mapping, and Live Inst went.
#[test]
fn the_previous_releases_patch_keeps_its_saved_values() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/saved_stores/v0.10.0");
    let mut patch = read_json(&root.join("default.patch.json"));
    let runtime = &mut patch["runtimeConfig"];
    runtime["shiftAuxBindings"]["aux2"]["pressAction"] =
        serde_json::json!({ "kind": "reset_behavior", "layer": 3 });
    runtime["layers"][1]["link"]["scanAxis"] = "columns".into();
    runtime["layers"][1]["link"]["pitch"]["yRestartEachSection"] = true.into();
    let full = playback_runtime::compose_system_patch_documents(
        &read_json(&root.join("system.json")),
        &patch,
    )
    .unwrap();
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.apply_config_payload(full).unwrap();
    let saved = runner
        .capture_config_snapshot()
        .into_local_patch_payload()
        .unwrap();
    let mut changed = std::collections::BTreeSet::new();
    collect_changes(
        &patch["runtimeConfig"],
        &saved["runtimeConfig"],
        String::new(),
        &mut changed,
    );
    let changed: Vec<_> = changed.iter().map(String::as_str).collect();
    assert_eq!(
        changed,
        [
            "/faders/tiles/*/shiftAction/actionType",
            "/layers/*/link/liveInst gone",
            "/layers/*/link/pitch/xRestartEachSection gone",
            "/layers/*/link/pitch/yRestartEachSection gone",
            "/shiftAuxBindings/aux2/pressAction/kind",
            "/shiftAuxBindings/aux3/pressAction/actionType",
        ]
    );
    let runtime = &saved["runtimeConfig"];
    let clear_grid =
        serde_json::json!({ "kind": "behavior_action", "actionType": "clearGrid", "layer": 4 });
    assert_eq!(
        runtime["shiftAuxBindings"]["aux3"]["pressAction"],
        clear_grid
    );
    assert_eq!(runtime["faders"]["tiles"][0]["shiftAction"], clear_grid);
    assert_eq!(
        runtime["shiftAuxBindings"]["aux2"]["pressAction"],
        serde_json::json!({ "kind": "restart_layer", "layer": 3 })
    );
    for (index, layer) in runtime["layers"].as_array().unwrap().iter().enumerate() {
        let mapping = if index == 1 { "repeat" } else { "continue" };
        assert_eq!(layer["link"]["scanMapping"], mapping, "layer {index}");
    }
}

/// The paths, list places as `*`, whose value in `before` is another or gone in `after`.
fn collect_changes(
    before: &Value,
    after: &Value,
    path: String,
    changed: &mut std::collections::BTreeSet<String>,
) {
    match (before, after) {
        (Value::Object(before), Value::Object(after)) => {
            for (key, value) in before {
                let path = format!("{path}/{key}");
                match after.get(key) {
                    Some(after) => collect_changes(value, after, path, changed),
                    None => drop(changed.insert(format!("{path} gone"))),
                }
            }
        }
        (Value::Array(before), Value::Array(after)) if before.len() == after.len() => {
            for (before, after) in before.iter().zip(after) {
                collect_changes(before, after, format!("{path}/*"), changed);
            }
        }
        _ if before == after => {}
        _ => drop(changed.insert(path)),
    }
}
