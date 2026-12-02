use super::added_config_keys::{for_each_object, is_kind, PATCH_DOCUMENTS, SYSTEM_DOCUMENTS};
use super::config_documents::SYSTEM_DOCUMENT_KIND;
use serde_json::{Map, Value};

const SYSTEM_DOCUMENT: &[&str] = &[SYSTEM_DOCUMENT_KIND];

/// Whether `key` is a System setting that went, as the retired keys below list it: a backup's
/// preferences skip it, and an Aux turn or a Faders tile on one loads with no target.
pub(crate) fn is_retired_system_scalar(key: &str) -> bool {
    RETIRED_RUNTIME_KEYS
        .iter()
        .any(|(documents, path, _)| *documents == SYSTEM_DOCUMENTS && *path == [key])
}

/// A System object of a backup's preferences without the fields that went from it.
pub(crate) fn without_retired_system_fields(key: &str, value: &Value) -> Value {
    without_retired_fields_in(&RETIRED_RUNTIME_KEYS, key, value)
}

fn without_retired_fields_in(keys: &[RetiredKey], key: &str, value: &Value) -> Value {
    let mut kept = value.clone();
    if let Some(fields) = kept.as_object_mut() {
        fields.retain(|field, _| {
            !keys.iter().any(|(documents, path, _)| {
                *documents == SYSTEM_DOCUMENTS && *path == [key, field.as_str()]
            })
        });
    }
    kept
}

type RetiredKey = (
    &'static [&'static str],
    &'static [&'static str],
    fn(&Value) -> bool,
);

const RETIRED_RUNTIME_KEYS: [RetiredKey; 22] = [
    (SYSTEM_DOCUMENT, &["auxBindings"], holds_no_binding),
    (SYSTEM_DOCUMENT, &["shiftAuxBindings"], holds_no_binding),
    (SYSTEM_DOCUMENTS, &["inputEventsWhilePaused"], |_| true),
    (PATCH_DOCUMENTS, &["sound", "noteLengthMs"], |_| true),
    (
        PATCH_DOCUMENTS,
        &["instruments", "*", "midi", "durationMs"],
        |_| true,
    ),
    (
        PATCH_DOCUMENTS,
        &["layers", "*", "link", "x", "from"],
        |_| true,
    ),
    (PATCH_DOCUMENTS, &["layers", "*", "link", "x", "to"], |_| {
        true
    }),
    (
        PATCH_DOCUMENTS,
        &["layers", "*", "link", "y", "from"],
        |_| true,
    ),
    (PATCH_DOCUMENTS, &["layers", "*", "link", "y", "to"], |_| {
        true
    }),
    (
        PATCH_DOCUMENTS,
        &["layers", "*", "link", "mapping", "scanned"],
        |_| true,
    ),
    (
        PATCH_DOCUMENTS,
        &["layers", "*", "link", "mapping", "scanned_empty"],
        |_| true,
    ),
    (
        PATCH_DOCUMENTS,
        &["layers", "*", "link", "eventEnabled"],
        |_| true,
    ),
    (
        PATCH_DOCUMENTS,
        &["layers", "*", "link", "stateNotesEnabled"],
        |_| true,
    ),
    (
        PATCH_DOCUMENTS,
        &["instruments", "*", "sample", "noteOff"],
        |_| true,
    ),
    (
        PATCH_DOCUMENTS,
        &["instruments", "*", "drum", "noteOff"],
        |_| true,
    ),
    (
        PATCH_DOCUMENTS,
        &["layers", "*", "link", "oneShotLengthMs"],
        |_| true,
    ),
    (
        PATCH_DOCUMENTS,
        &["layers", "*", "link", "arp", "source"],
        |_| true,
    ),
    (
        PATCH_DOCUMENTS,
        &["layers", "*", "link", "mapping", "activate", "delaySteps"],
        |_| true,
    ),
    (
        PATCH_DOCUMENTS,
        &["layers", "*", "link", "mapping", "stable", "delaySteps"],
        |_| true,
    ),
    (
        PATCH_DOCUMENTS,
        &["layers", "*", "link", "mapping", "deactivate", "delaySteps"],
        |_| true,
    ),
    (
        PATCH_DOCUMENTS,
        &["layers", "*", "link", "arp", "stepIntervalSteps"],
        |_| true,
    ),
    (
        PATCH_DOCUMENTS,
        &["layers", "*", "link", "arp", "noteLengthMs"],
        |_| true,
    ),
];

/// Loading drops each runtime key in `RETIRED_RUNTIME_KEYS` from documents of the listed kinds
/// when its saved value passes the entry's check (a `*` step stands for every array item): a
/// System saved by 0.8.14 still carries empty Aux banks that only the patch owns now, while a
/// System with real bindings stays rejected, and a patch's global Note Length and per-slot MIDI
/// Duration went when each layer's Link got its One-Shot Len, and each Link axis's layer-wide
/// From/To never had a row or any effect, and a scan plays the Events mappings now instead of its
/// own scanned and empty-scan mappings, and a layer's Event Triggers and State Notes went when
/// Note Preview took over presses and the Hold row alone decided Hold notes, and the Sampler's and
/// Drum's Note Off went when every One-Shot instrument got its own, and each layer's One-Shot Len
/// went when a One-Shot note took its length from its instrument's Gate, and each layer's Arp
/// Source went when every Arp run became the notes its layer delivers together, and each Link
/// event's whole-step Delay went when Delay became a fraction of the step, and the Arp's
/// whole-step Step and its Length in ms went when the Arp became a pool of the keys down, played
/// at a note-value Speed for a Gate of each turn. Use an entry
/// only for a value that can go; anything a save still needs means normalizing the existing
/// stores. A patch's `mappingConfig` rows also drop the `durationMs` that went with One-Shot Len.
pub(crate) fn without_retired_keys(document: &Value) -> Value {
    let mut cleaned = without_runtime_keys(document, &RETIRED_RUNTIME_KEYS);
    if is_kind(document, PATCH_DOCUMENTS) {
        for row in ["activate", "deactivate", "stable"] {
            if let Some(target) = cleaned
                .pointer_mut(&format!("/mappingConfig/{row}"))
                .and_then(Value::as_object_mut)
            {
                target.remove("durationMs");
            }
        }
        if let Some(runtime) = cleaned.get_mut("runtimeConfig") {
            for bank in ["auxBindings", "shiftAuxBindings"] {
                for_each_object(runtime, &[bank], &mut |bank| {
                    for binding in bank.values_mut().filter_map(Value::as_object_mut) {
                        clear_retired_target(binding, "turnKey");
                    }
                });
            }
            for_each_object(runtime, &["faders", "tiles", "*"], &mut |tile| {
                clear_retired_target(tile, "target");
            });
        }
    }
    cleaned
}

fn clear_retired_target(object: &mut Map<String, Value>, field: &str) {
    if object
        .get(field)
        .and_then(Value::as_str)
        .is_some_and(is_retired_system_scalar)
    {
        object.insert(field.into(), Value::Null);
    }
}

fn holds_no_binding(bank: &Value) -> bool {
    bank.as_object()
        .is_some_and(|bank| bank.values().all(Value::is_null))
}

fn without_runtime_keys(document: &Value, keys: &[RetiredKey]) -> Value {
    let mut cleaned = document.clone();
    if let Some(runtime) = cleaned.get_mut("runtimeConfig") {
        for (_, path, retire) in keys.iter().filter(|(kinds, ..)| is_kind(document, kinds)) {
            let Some((key, parents)) = path.split_last() else {
                continue;
            };
            for_each_object(runtime, parents, &mut |parent| {
                if parent.get(*key).is_some_and(retire) {
                    parent.remove(*key);
                }
            });
        }
    }
    cleaned
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_retired_nested_system_field_is_dropped_and_its_siblings_stay() {
        let keys: [super::RetiredKey; 1] =
            [(super::SYSTEM_DOCUMENTS, &["midi", "retiredField"], |_| true)];
        let value = json!({ "retiredField": true, "enabled": true });
        assert_eq!(
            super::without_retired_fields_in(&keys, "midi", &value),
            json!({ "enabled": true })
        );
        assert_eq!(
            super::without_retired_fields_in(&keys, "usb", &value),
            value
        );
    }

    use super::super::added_config_keys::SYSTEM_DOCUMENTS;
    use super::super::{compose_local_system_patch_documents, split_system_patch_documents};
    use super::without_runtime_keys;
    use crate::runtime::CoreRunner;
    use serde_json::{json, Value};

    const PI_DEFAULT: &str = include_str!("../../../../config/generated/pi/default.json");

    #[test]
    fn a_retired_runtime_key_is_dropped_before_the_strict_checks() {
        let full: Value = serde_json::from_str(PI_DEFAULT).unwrap();
        let documents = split_system_patch_documents(&full).unwrap();
        let mut old_system = documents.system.clone();
        old_system["runtimeConfig"]["retiredTestKey"] = json!(true);

        assert!(compose_local_system_patch_documents(&old_system, &documents.patch).is_err());
        let keys: [super::RetiredKey; 1] = [(SYSTEM_DOCUMENTS, &["retiredTestKey"], |_| true)];
        let cleaned = without_runtime_keys(&old_system, &keys);
        assert_eq!(cleaned, documents.system);
        assert!(compose_local_system_patch_documents(&cleaned, &documents.patch).is_ok());
        assert_eq!(
            without_runtime_keys(&documents.patch, &keys),
            documents.patch
        );
    }

    /// A patch saved before the Gate: each layer carries a One-Shot Len, each mapping row a
    /// `durationMs`, no instrument a Gate.
    fn patch_with_one_shot_len(patch: &mut Value) {
        for (row, ms) in [("activate", 150), ("deactivate", 90), ("stable", 130)] {
            patch["mappingConfig"][row]["durationMs"] = json!(ms);
        }
        let runtime = &mut patch["runtimeConfig"];
        for layer in runtime["layers"].as_array_mut().unwrap() {
            layer["link"]["oneShotLengthMs"] = json!(150);
        }
        for instrument in runtime["instruments"].as_array_mut().unwrap() {
            let instrument = instrument.as_object_mut().unwrap();
            for key in ["gateMode", "gateMs", "gateNote"] {
                instrument.remove(key);
            }
        }
    }

    fn assert_loaded_with_gates(patch: &Value) {
        for row in ["activate", "deactivate", "stable"] {
            assert!(patch["mappingConfig"][row].get("durationMs").is_none());
        }
        let runtime = &patch["runtimeConfig"];
        for layer in runtime["layers"].as_array().unwrap() {
            assert!(layer["link"].get("oneShotLengthMs").is_none());
        }
        for instrument in runtime["instruments"].as_array().unwrap() {
            assert_eq!(instrument["gateMode"], json!("ms"));
            assert_eq!(instrument["gateMs"], json!(150));
            assert_eq!(instrument["gateNote"], json!("1/16"));
        }
    }

    #[test]
    fn a_patch_saved_with_note_length_midi_duration_and_one_shot_len_loads_with_gates() {
        let full: Value = serde_json::from_str(PI_DEFAULT).unwrap();
        let documents = split_system_patch_documents(&full).unwrap();
        let mut old_patch = documents.patch.clone();
        let runtime = &mut old_patch["runtimeConfig"];
        runtime["sound"]["noteLengthMs"] = json!(120);
        runtime["instruments"][4]["midi"]["durationMs"] = json!(200);
        patch_with_one_shot_len(&mut old_patch);

        let composed = compose_local_system_patch_documents(&documents.system, &old_patch)
            .expect("a patch from before the Gate loads");
        let runtime = &composed["runtimeConfig"];
        assert!(runtime["sound"].get("noteLengthMs").is_none());
        assert!(runtime["instruments"][4]["midi"]
            .get("durationMs")
            .is_none());
        assert_loaded_with_gates(&composed);
    }

    #[test]
    fn a_preset_and_a_backup_with_a_retired_key_load() {
        let full: Value = serde_json::from_str(PI_DEFAULT).unwrap();
        let documents = split_system_patch_documents(&full).unwrap();
        let mut old_patch = documents.patch.clone();
        let runtime = &mut old_patch["runtimeConfig"];
        runtime["sound"]["noteLengthMs"] = json!(120);
        patch_with_one_shot_len(&mut old_patch);

        let mut runner = crate::NativeRunner::new(crate::NativeRunnerConfig::default()).unwrap();
        runner
            .send(crate::HostMessage::RuntimeResult {
                result: crate::RuntimeStoreResult::LoadPresetResult {
                    name: "Old".into(),
                    payload: Some(old_patch.clone()),
                },
            })
            .unwrap();
        assert_eq!(
            runner.patch_store.current_preset_name.as_deref(),
            Some("Old")
        );

        let restored = crate::user_data_bundle::reconstruct_user_data_archive(
            &full,
            &documents.system,
            &documents.patch,
            &old_patch,
            &old_patch,
            &crate::UserPreferenceDelta::empty(),
        )
        .expect("a backup with a retired key restores");
        let runtime = &restored.current_patch["runtimeConfig"];
        assert!(runtime["sound"].get("noteLengthMs").is_none());
        assert_loaded_with_gates(&restored.current_patch);
    }

    #[test]
    fn a_patch_saved_with_layer_axis_from_and_to_loads_without_them() {
        let full: Value = serde_json::from_str(PI_DEFAULT).unwrap();
        let documents = split_system_patch_documents(&full).unwrap();
        let mut old_patch = documents.patch.clone();
        for layer in old_patch["runtimeConfig"]["layers"].as_array_mut().unwrap() {
            for axis in ["x", "y"] {
                layer["link"][axis]["from"] = json!(0);
                layer["link"][axis]["to"] = json!(7);
            }
        }

        let composed = compose_local_system_patch_documents(&documents.system, &old_patch)
            .expect("a patch with the old axis From/To loads");
        for layer in composed["runtimeConfig"]["layers"].as_array().unwrap() {
            for axis in ["x", "y"] {
                assert!(layer["link"][axis].get("from").is_none());
                assert!(layer["link"][axis].get("to").is_none());
            }
        }
    }

    #[test]
    fn a_patch_saved_with_an_arp_source_loads_without_it() {
        let full: Value = serde_json::from_str(PI_DEFAULT).unwrap();
        let documents = split_system_patch_documents(&full).unwrap();
        let mut old_patch = documents.patch.clone();
        for (index, layer) in old_patch["runtimeConfig"]["layers"]
            .as_array_mut()
            .unwrap()
            .iter_mut()
            .enumerate()
        {
            let source = if index % 2 == 0 {
                "held"
            } else {
                "simultaneous"
            };
            layer["link"]["arp"]["source"] = json!(source);
        }

        let composed = compose_local_system_patch_documents(&documents.system, &old_patch)
            .expect("a patch with an Arp Source loads");
        for layer in composed["runtimeConfig"]["layers"].as_array().unwrap() {
            assert!(layer["link"]["arp"].get("source").is_none());
        }
    }

    #[test]
    fn a_patch_saved_with_whole_step_delays_loads_with_no_delay() {
        let full: Value = serde_json::from_str(PI_DEFAULT).unwrap();
        let documents = split_system_patch_documents(&full).unwrap();
        let mut old_patch = documents.patch.clone();
        for layer in old_patch["runtimeConfig"]["layers"].as_array_mut().unwrap() {
            for row in ["activate", "stable", "deactivate"] {
                let event = layer["link"]["mapping"][row].as_object_mut().unwrap();
                event.remove("delay");
                event.insert("delaySteps".into(), json!(2));
            }
        }

        let composed = compose_local_system_patch_documents(&documents.system, &old_patch)
            .expect("a patch with whole-step delays loads");
        for layer in composed["runtimeConfig"]["layers"].as_array().unwrap() {
            for row in ["activate", "stable", "deactivate"] {
                let event = &layer["link"]["mapping"][row];
                assert!(event.get("delaySteps").is_none());
                assert_eq!(event["delay"], json!("0"));
            }
        }
    }

    #[test]
    fn a_system_aux_bank_is_dropped_but_a_patch_keeps_its_own() {
        let full: Value = serde_json::from_str(PI_DEFAULT).unwrap();
        let documents = split_system_patch_documents(&full).unwrap();
        let mut old_system = documents.system.clone();
        let empty = json!({ "aux1": null, "aux2": null, "aux3": null });
        old_system["runtimeConfig"]["auxBindings"] = empty.clone();
        old_system["runtimeConfig"]["shiftAuxBindings"] = empty;

        assert!(compose_local_system_patch_documents(&old_system, &documents.patch).is_ok());
        assert_eq!(
            super::without_retired_keys(&documents.patch),
            documents.patch
        );
    }

    /// A full config takes the same retired and added keys as a patch: one saved before Note
    /// Preview and the One-Shot Note Off, with the scan's own mappings, State Notes and the
    /// Drum's and Sampler's Note Off, applies with the new keys at their defaults.
    #[test]
    fn a_full_config_with_this_releases_retired_keys_applies() {
        let mut full: Value = serde_json::from_str(PI_DEFAULT).unwrap();
        let runtime = &mut full["runtimeConfig"];
        for layer in runtime["layers"].as_array_mut().unwrap() {
            let link = layer["link"].as_object_mut().unwrap();
            link.remove("notePreview");
            link.remove("scanLanes");
            link.insert("eventEnabled".into(), json!(true));
            link.insert("stateNotesEnabled".into(), json!(true));
            link["mapping"]["scanned"] = json!({ "slot": 0, "action": "note_on" });
        }
        for instrument in runtime["instruments"].as_array_mut().unwrap() {
            instrument.as_object_mut().unwrap().remove("noteOff");
            instrument["sample"]["noteOff"] = json!("cut");
            instrument["drum"]["noteOff"] = json!("ignore");
        }
        let mut runner = crate::NativeRunner::new(crate::NativeRunnerConfig::default()).unwrap();
        runner
            .apply_config_payload(full)
            .expect("an older full config applies");
        let saved = runner.config_payload();
        for layer in saved["runtimeConfig"]["layers"].as_array().unwrap() {
            let behavior = layer["build"]["behaviorId"].as_str().unwrap();
            let previews = !matches!(behavior, "keys" | "looper" | "none" | "pong" | "blockout");
            assert_eq!(layer["link"]["notePreview"], json!(previews), "{behavior}");
            assert!(layer["link"].get("eventEnabled").is_none());
        }
        for instrument in saved["runtimeConfig"]["instruments"].as_array().unwrap() {
            assert_eq!(instrument["noteOff"], json!("ignore"));
            assert!(instrument["sample"].get("noteOff").is_none());
        }
    }
}
