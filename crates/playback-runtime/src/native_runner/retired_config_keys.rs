use super::added_config_keys::{is_kind, PATCH_DOCUMENTS, SYSTEM_DOCUMENTS};
use super::json_path::{for_each_object, for_each_value};
use super::menu_key_upgrade::LABELED_TARGETS;
use super::PATCH_KIND;
use crate::native_menu::section_labels::{is_system_action, is_system_setting_key};
use crate::native_menu::PlatformAction;
use serde_json::{Map, Value};

/// Whether the System setting at `path` went, as the retired keys below list it: a backup's
/// preferences skip it.
pub(crate) fn is_retired_system_setting(path: &[&str]) -> bool {
    RETIRED_RUNTIME_KEYS
        .iter()
        .any(|(documents, retired, _)| *documents == SYSTEM_DOCUMENTS && *retired == path)
}

type RetiredKey = (
    &'static [&'static str],
    &'static [&'static str],
    fn(&Value) -> bool,
);

/// CPU Guard, then Polyphony, moved from the patch into System in 0.9.4, and Link's Vel Scale and
/// Vel Curve went in 0.10.0, when each instrument got its own, so a patch has no `sound` left.
const PATCH_SOUND: RetiredKey = (&[PATCH_KIND], &["sound"], |_| true);
const LINK_VEL_SCALE: RetiredKey = (PATCH_DOCUMENTS, &["sound", "velocityScalePct"], |_| true);
const LINK_VEL_CURVE: RetiredKey = (PATCH_DOCUMENTS, &["sound", "velocityCurve"], |_| true);
/// Sync external listens to clock by itself since 0.9.6, so Clock In went.
const SYSTEM_CLOCK_IN: RetiredKey = (SYSTEM_DOCUMENTS, &["midi", "clockInEnabled"], |_| true);
/// Notes Thru went when a MIDI Inst. came to get only what Link sends it.
const SYSTEM_NOTES_THRU: RetiredKey = (SYSTEM_DOCUMENTS, &["midi", "notesThru"], |_| true);

/// A tile's intensity took over from Link's Vel Levels and Tile Level in 0.10.0.
const LINK_VEL_LEVELS: RetiredKey = (
    PATCH_DOCUMENTS,
    &["layers", "*", "link", "pitch", "velocityLevels"],
    |_| true,
);
const LINK_TILE_LEVEL: RetiredKey = (
    PATCH_DOCUMENTS,
    &["layers", "*", "link", "pitch", "tileStamp", "level"],
    |_| true,
);
const NOTE_STAMP_LEVELS: RetiredKey = (
    PATCH_DOCUMENTS,
    &["layers", "*", "link", "pitch", "noteStamps", "*", "level"],
    |_| true,
);
/// Prob Note Off, which spared Hold instruments, became Always Note Off, its opposite, in 0.10.0.
const LINK_PROB_NOTE_OFF: RetiredKey = (
    PATCH_DOCUMENTS,
    &["layers", "*", "link", "triggerProbabilityNoteOffs"],
    |_| true,
);
/// Change At went when Launch At took over the pages whose changes wait.
const LINK_CHANGE_AT: RetiredKey = (
    PATCH_DOCUMENTS,
    &["layers", "*", "link", "changeAt"],
    |_| true,
);
/// Live Inst went when hands took over the Tile On instrument.
const LINK_LIVE_INST: RetiredKey = (
    PATCH_DOCUMENTS,
    &["layers", "*", "link", "liveInst"],
    |_| true,
);

#[cfg(not(test))]
const RETIRED_RUNTIME_KEYS: &[RetiredKey] = &[
    PATCH_SOUND,
    LINK_VEL_SCALE,
    LINK_VEL_CURVE,
    SYSTEM_CLOCK_IN,
    SYSTEM_NOTES_THRU,
    LINK_VEL_LEVELS,
    LINK_TILE_LEVEL,
    NOTE_STAMP_LEVELS,
    LINK_PROB_NOTE_OFF,
    LINK_CHANGE_AT,
    LINK_LIVE_INST,
];
/// Unit tests run every retired-key path on one synthetic System setting.
#[cfg(test)]
const RETIRED_RUNTIME_KEYS: &[RetiredKey] = &[
    PATCH_SOUND,
    LINK_VEL_SCALE,
    LINK_VEL_CURVE,
    SYSTEM_CLOCK_IN,
    SYSTEM_NOTES_THRU,
    LINK_VEL_LEVELS,
    LINK_TILE_LEVEL,
    NOTE_STAMP_LEVELS,
    LINK_PROB_NOTE_OFF,
    LINK_CHANGE_AT,
    LINK_LIVE_INST,
    (SYSTEM_DOCUMENTS, &[tests::RETIRED_TEST_SETTING], |_| true),
];

/// Loading drops each runtime key in `RETIRED_RUNTIME_KEYS` from documents of the listed kinds
/// when its saved value passes the entry's check (a `*` step stands for every array item), and a
/// patch's mappings on a System setting or action, retired ones included, load with no target:
/// mappings are for performance. A patch's root `mappingConfig` goes too: Link sets every field it
/// held per layer. Use an entry only for a value that can go; anything a save still needs means
/// normalizing the existing stores.
pub(crate) fn without_retired_keys(document: &Value) -> Value {
    let mut cleaned = without_runtime_keys(document, RETIRED_RUNTIME_KEYS);
    if is_kind(document, PATCH_DOCUMENTS) {
        if let Some(object) = cleaned.as_object_mut() {
            object.remove("mappingConfig");
        }
        if let Some(runtime) = cleaned.get_mut("runtimeConfig") {
            without_system_targets(runtime);
        }
    }
    cleaned
}

fn without_system_targets(runtime: &mut Value) {
    for bank in ["auxBindings", "shiftAuxBindings"] {
        for_each_object(runtime, &[bank], &mut |bank| {
            for binding in bank.values_mut().filter_map(Value::as_object_mut) {
                clear_system_turn(binding, "turnKey");
                clear_system_click(binding, "pressAction");
            }
        });
    }
    for_each_object(runtime, &["faders", "tiles", "*"], &mut |tile| {
        clear_system_turn(tile, "target");
        clear_system_click(tile, "action");
        clear_system_click(tile, "shiftAction");
    });
    for path in LABELED_TARGETS {
        for_each_value(runtime, path, &mut clear_system_binding);
    }
}

fn clear_system_turn(object: &mut Map<String, Value>, field: &str) {
    if object
        .get(field)
        .and_then(Value::as_str)
        .is_some_and(is_system_setting_key)
    {
        object.insert(field.into(), Value::Null);
    }
}

fn clear_system_click(object: &mut Map<String, Value>, field: &str) {
    if object
        .get(field)
        .filter(|action| action["kind"] == "platform_effect")
        .and_then(|action| action["action"].as_str())
        .and_then(PlatformAction::parse)
        .is_some_and(|action| is_system_action(&action))
    {
        object.insert(field.into(), Value::Null);
    }
}

fn clear_system_binding(binding: &mut Value) {
    if binding["key"].as_str().is_some_and(is_system_setting_key) {
        *binding = Value::Null;
    }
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
    use super::super::added_config_keys::{PATCH_DOCUMENTS, SYSTEM_DOCUMENTS};
    use super::super::{compose_system_patch_documents, split_system_patch_documents};
    use super::{without_runtime_keys, RetiredKey};
    use serde_json::{json, Value};

    pub(super) const RETIRED_TEST_SETTING: &str = "retiredTestSetting";

    #[test]
    fn a_system_saved_with_a_retired_setting_loads_without_it() {
        let full: Value = crate::pi_default_config();
        let documents = split_system_patch_documents(&full).unwrap();
        let mut old_system = documents.system.clone();
        old_system["runtimeConfig"][RETIRED_TEST_SETTING] = json!(true);
        let composed = compose_system_patch_documents(&old_system, &documents.patch)
            .expect("a System with a retired setting loads");
        assert!(composed["runtimeConfig"]
            .get(RETIRED_TEST_SETTING)
            .is_none());
    }

    #[test]
    fn a_retired_runtime_key_is_dropped_before_the_strict_checks() {
        let full: Value = crate::pi_default_config();
        let documents = split_system_patch_documents(&full).unwrap();
        let mut old_system = documents.system.clone();
        old_system["runtimeConfig"]["retiredTestKey"] = json!(true);

        assert!(compose_system_patch_documents(&old_system, &documents.patch).is_err());
        let keys: [RetiredKey; 1] = [(SYSTEM_DOCUMENTS, &["retiredTestKey"], |_| true)];
        let cleaned = without_runtime_keys(&old_system, &keys);
        assert_eq!(cleaned, documents.system);
        assert!(compose_system_patch_documents(&cleaned, &documents.patch).is_ok());
        assert_eq!(
            without_runtime_keys(&documents.patch, &keys),
            documents.patch
        );
    }

    #[test]
    fn a_retired_key_goes_from_every_array_item_only_when_its_check_passes() {
        let keys: [RetiredKey; 1] = [(
            PATCH_DOCUMENTS,
            &["layers", "*", "link", "retiredTestKey"],
            Value::is_null,
        )];
        let patch = json!({
            "kind": "octessera.patch",
            "runtimeConfig": { "layers": [
                { "link": { "retiredTestKey": null, "kept": 1 } },
                { "link": { "retiredTestKey": 2 } }
            ] }
        });
        assert_eq!(
            without_runtime_keys(&patch, &keys)["runtimeConfig"]["layers"],
            json!([{ "link": { "kept": 1 } }, { "link": { "retiredTestKey": 2 } }])
        );
    }

    /// Link sets every note-mapping field per layer, so a patch saves no root `mappingConfig`
    /// and an older one that has it loads without it.
    #[test]
    fn a_patch_saves_no_mapping_config_and_an_old_one_loads_without_it() {
        let full: Value = crate::pi_default_config();
        let documents = split_system_patch_documents(&full).unwrap();
        assert!(documents.patch.get("mappingConfig").is_none());
        let mut old_patch = documents.patch.clone();
        old_patch["mappingConfig"] = json!({ "baseMidiNote": 24, "scale": [0, 3, 5, 7, 10] });
        let composed = compose_system_patch_documents(&documents.system, &old_patch)
            .expect("a patch with a root mappingConfig loads");
        assert!(composed.get("mappingConfig").is_none());
    }
}
