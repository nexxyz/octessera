//! A patch saved by 0.8.15, with a Delay and Retrig on each Link event row, loads on every path
//! with its On row's timing as stamp 1; the patch paths load the 0.8.15 store fixture.

use super::super::super::split_system_patch_documents;
use super::*;

/// Each layer's timing per row (On, Hold, Off), as 0.8.15 saved it.
type RowTimings = [[(&'static str, u8); 3]; LAYER_COUNT];

/// The factory default patch and System a 0.8.15 store holds.
const STORE_0815_PATCH: &str =
    include_str!("../../../../tests/fixtures/saved_stores/v0.8.15/default.patch.json");
const STORE_0815_SYSTEM: &str =
    include_str!("../../../../tests/fixtures/saved_stores/v0.8.15/system.json");

/// `document` as 0.8.15 saved it: no Delay Stamps, and each event row's own Delay and Retrig.
fn as_saved_by_0815(document: &Value, timings: &RowTimings) -> Value {
    let mut old = document.clone();
    for layer in old["runtimeConfig"]["layers"].as_array_mut().unwrap() {
        let link = layer["link"].as_object_mut().unwrap();
        link.remove("delayStamps");
        link.remove("delayStampTiles");
    }
    with_row_timings(old, timings)
}

/// A 0.8.15 `document` with these Delay and Retrig on its event rows.
fn with_row_timings(mut old: Value, timings: &RowTimings) -> Value {
    let layers = old["runtimeConfig"]["layers"].as_array_mut().unwrap();
    for (layer, rows) in layers.iter_mut().zip(timings) {
        for (row, (delay, retrig)) in ["activate", "stable", "deactivate"].iter().zip(rows) {
            let event = layer["link"]["mapping"][*row].as_object_mut().unwrap();
            event.insert("delay".into(), json!(delay));
            event.insert("retriggerCount".into(), json!(retrig));
        }
    }
    old
}

/// The 0.8.15 store's patch with these row timings.
fn stored_0815_patch(timings: &RowTimings) -> Value {
    with_row_timings(serde_json::from_str(STORE_0815_PATCH).unwrap(), timings)
}

fn timings() -> RowTimings {
    let mut timings = [[("0", 0); 3]; LAYER_COUNT];
    timings[0] = [("3/8", 2), ("5/8", 1), ("3/4", 0)];
    timings[1] = [("0", 0), ("0", 0), ("1/2", 0)];
    timings[2] = [("0", 1), ("0", 0), ("0", 0)];
    timings
}

/// Layer 0 waits Delay 3/8 with 2 Retrig copies on every tile, layer 2 repeats once on every tile,
/// and layer 1, whose On never waited, paints nothing, whatever its Off did.
fn assert_upgraded(layers: &[NativeLayer], path: &str) {
    let stamp = |layer: usize| layers[layer].link.stamp_timing(1);
    assert_eq!(
        (stamp(0).delay.wire_name(), stamp(0).retrigger_count),
        ("3/8", 2),
        "{path}"
    );
    assert_eq!(
        (stamp(2).delay.wire_name(), stamp(2).retrigger_count),
        ("0", 1),
        "{path}"
    );
    for (layer, painted) in [(0, 1), (1, 0), (2, 1), (3, 0)] {
        assert!(
            layers[layer]
                .link
                .delay_stamp_tiles
                .iter()
                .all(|tile| *tile == painted),
            "{path}: layer {layer}"
        );
    }
    for layer in layers {
        assert!(
            (2..=4).all(|stamp| layer.link.stamp_timing(stamp) == Default::default()),
            "{path}"
        );
    }
}

fn painted_runner() -> NativeRunner {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.layers[1].link.stamp_every_tile("2/3", 0);
    runner
}

#[test]
fn a_0815_full_config_loads_its_on_timing_as_stamp_one() {
    let mut runner = painted_runner();
    let old = as_saved_by_0815(&runner.config_payload(), &timings());
    runner.apply_config_payload(old).unwrap();
    assert_upgraded(&runner.layers, "full config");
}

#[test]
fn a_0815_patch_loads_its_on_timing_as_stamp_one_on_every_patch_path() {
    let runner = painted_runner();
    let system: Value = serde_json::from_str(STORE_0815_SYSTEM).unwrap();
    let patch = stored_0815_patch(&timings());

    let mut loaded = painted_runner();
    loaded
        .apply_patch_payload_preserving_device(patch.clone())
        .unwrap();
    assert_upgraded(&loaded.layers, "patch load");

    let full = super::super::super::compose_system_patch_documents(&system, &patch).unwrap();
    let mut composed = painted_runner();
    composed.apply_config_payload(full).unwrap();
    assert_upgraded(&composed.layers, "stored system and patch");

    let canonical = runner.config_payload();
    let preset = normalize_user_data_patch_payload(patch, &canonical).unwrap();
    let mut imported = painted_runner();
    imported
        .apply_patch_payload_preserving_device(preset)
        .unwrap();
    assert_upgraded(&imported.layers, "user preset import");
}

/// The shipped defaults as 0.8.15 generated them, every row at no Delay or Retrig, load with
/// no stamp painted and as today's defaults load, and so does the 0.8.15 store's default patch.
#[test]
fn the_0815_shipped_defaults_load_as_todays() {
    let stored = stored_0815_patch(&[[("0", 0); 3]; LAYER_COUNT]);
    let today = super::super::super::with_added_keys(
        &split_system_patch_documents(&crate::pi_default_config())
            .unwrap()
            .patch,
    );
    assert_ne!(stored, today);
    // 0.9.5 moved the factory patch's MIDI channels from 1 to each slot's number and its Sampler
    // Gain from 286% to 100%, the same recorded level; 0.9.6 moved the factory Ducks to Threshold
    // 0.3, Amount 55% and Release 100 ms; the default Scan Unit, unheard on a layer that does not
    // scan, became 1/8 after 0.10.0, when the empty L7 and I7 became a Keys layer on an FM; the
    // boards' stores are normalized by hand, so an old default only differs there.
    let loaded = |old: &Value| {
        let mut loaded =
            super::super::super::with_added_keys(&super::super::super::without_retired_keys(old));
        for (slot, instrument) in loaded["runtimeConfig"]["instruments"]
            .as_array_mut()
            .unwrap()
            .iter_mut()
            .enumerate()
        {
            instrument["midi"]["channel"] = json!(slot + 1);
            if instrument["drum"]["baseVelocity"] == 127 {
                instrument["drum"]["baseVelocity"] = json!(96);
            }
            if instrument["sample"]["amp"]["gainPct"] == 286 {
                instrument["sample"]["amp"]["gainPct"] = json!(100);
            }
            if instrument["type"] != "sampler" {
                instrument["sample"]["baseVelocity"] = json!(96);
                instrument["sample"]["velocityLevelsEnabled"] = json!(true);
            }
        }
        if loaded["runtimeConfig"]["layers"][6]["build"]["behaviorId"] == "none" {
            for part in ["layers", "instruments"] {
                loaded["runtimeConfig"][part][6] = today["runtimeConfig"][part][6].clone();
            }
        }
        for layer in loaded["runtimeConfig"]["layers"].as_array_mut().unwrap() {
            let link = &mut layer["link"];
            if link["scanMode"] == "none" && link["scanUnit"] == "1/16" {
                link["scanUnit"] = json!("1/8");
            }
        }
        for bus in loaded["runtimeConfig"]["mixer"]["buses"]
            .as_array_mut()
            .unwrap()
        {
            for slot in ["slot1", "slot2", "slot3"] {
                if bus[slot]["type"] == "duck" && bus[slot]["duck"]["threshold"] == 0.08 {
                    bus[slot]["duck"]["threshold"] = json!(0.3);
                    bus[slot]["duck"]["amountPct"] = json!(55);
                    bus[slot]["duck"]["releaseMs"] = json!(100);
                }
            }
        }
        loaded
    };
    assert_eq!(loaded(&stored), today);
    for today in [crate::pi_default_config(), crate::desktop_default_config()] {
        let old = as_saved_by_0815(&today, &[[("0", 0); 3]; LAYER_COUNT]);
        assert_ne!(old, today);
        assert_eq!(loaded(&old), super::super::super::with_added_keys(&today));
    }
}

/// A 0.8.15 store keeps the keys 0.8.15 added (Notes In Transpose, a MIDI Drum Duration
/// of 0 for Off) through the stamp upgrade.
#[test]
fn a_0815_config_keeps_its_own_keys() {
    let mut runner = painted_runner();
    runner.midi.notes_in_transpose = true;
    runner.instruments[2].kind = InstrumentType::MidiDrum;
    runner.instruments[2].midi_drum.settings.gate.ms = 0;
    let old = as_saved_by_0815(&runner.config_payload(), &timings());

    let mut loaded = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    loaded.apply_config_payload(old).unwrap();

    assert_upgraded(&loaded.layers, "0.8.15 keys");
    assert!(loaded.midi.notes_in_transpose);
    assert_eq!(loaded.instruments[2].kind, InstrumentType::MidiDrum);
    assert_eq!(loaded.instruments[2].midi_drum.settings.gate.ms, 0);
}

/// A transfer bundle exported by 0.8.15 imports: its patches pass the bundle's canonical check
/// and apply with their On timing as stamp 1.
#[test]
fn a_0815_transfer_bundle_imports_its_presets_with_their_on_timing_as_stamp_one() {
    use crate::user_data_bundle::{
        apply_user_data_patch_and_preferences, decode_user_data_bundle, encode_user_data_bundle,
        manifest_for_user_data_bundle, new_user_data_bundle, UserDataBundleMetadata,
        UserDataMusicalState, UserDataPreset, UserPreferenceDelta,
    };
    let runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    let canonical = runner.config_payload();
    let patch = split_system_patch_documents(&canonical).unwrap().patch;
    let state = || UserDataMusicalState {
        patch: patch.clone(),
    };
    let mut bundle = new_user_data_bundle(
        UserDataBundleMetadata {
            board_profile: "desktop-simulator".into(),
            runtime_version: "0.8.15".into(),
        },
        vec![UserDataPreset {
            display_name: "Bouncy".into(),
            patch: patch.clone(),
        }],
        state(),
        state(),
        UserPreferenceDelta::empty(),
        false,
        Vec::new(),
        &canonical,
    )
    .unwrap();
    let old = as_saved_by_0815(&patch, &timings());
    bundle.presets[0].patch = old.clone();
    bundle.current_state.patch = old;
    bundle.manifest = manifest_for_user_data_bundle(&bundle).unwrap();
    let bytes = encode_user_data_bundle(&bundle).unwrap();

    let imported = decode_user_data_bundle(&bytes, &canonical).unwrap();
    for patch in [&imported.presets[0].patch, &imported.current_state.patch] {
        let applied =
            apply_user_data_patch_and_preferences(&canonical, patch, &imported.preferences)
                .unwrap();
        let mut loaded = painted_runner();
        loaded.apply_config_payload(applied).unwrap();
        assert_upgraded(&loaded.layers, "transfer bundle");
    }
}
