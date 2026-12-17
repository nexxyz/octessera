//! 0.9.6 saves a bus Delay's Time Mode as 0 (ms) or 1 (note) and its Time Note as an index of
//! its note value. Loading a patch saved before then numbers both in every Delay block, active
//! or kept, and turns a target on Time Note into a number target that steps through those
//! indexes.

use super::fx_param_specs::fx_param_spec;
use super::json_path::{for_each_object, for_each_value};
use super::menu_key_upgrade::LABELED_TARGETS;
use crate::timing_units::LFO_PERIOD_OPTIONS;
use serde_json::{json, Value};

pub(super) fn number_delay_times(document: &mut Value) {
    let Some(runtime) = document.get_mut("runtimeConfig") else {
        return;
    };
    for_each_object(runtime, &["mixer", "buses", "*"], &mut |bus| {
        for slot in bus.values_mut() {
            if let Some(delay) = slot.get_mut("delay").and_then(Value::as_object_mut) {
                let mode = match delay.get("timeMode").and_then(Value::as_str) {
                    Some("ms") => Some(0),
                    Some("note") => Some(1),
                    _ => None,
                };
                if let Some(mode) = mode {
                    delay.insert("timeMode".into(), json!(mode));
                }
                let note = delay.get("timeNote").and_then(Value::as_str);
                if let Some(index) = note.and_then(note_index) {
                    delay.insert("timeNote".into(), json!(index));
                }
            }
        }
    });
    for path in LABELED_TARGETS {
        for_each_value(runtime, path, &mut number_time_note_target);
    }
}

fn note_index(note: &str) -> Option<usize> {
    LFO_PERIOD_OPTIONS.iter().position(|option| *option == note)
}

/// A target on a bus Delay's Time Note chose among its notes; it now steps through their
/// indexes.
fn number_time_note_target(target: &mut Value) {
    let on_time_note = target
        .get("key")
        .and_then(Value::as_str)
        .is_some_and(|key| key.starts_with("mixer.buses.") && key.ends_with(".delay.timeNote"));
    let Some(target) = target.as_object_mut().filter(|_| on_time_note) else {
        return;
    };
    let Some(spec) = fx_param_spec("delay", "timeNote") else {
        return;
    };
    if target.get("kind").and_then(Value::as_str) != Some("enum") {
        return;
    }
    target.insert("kind".into(), json!("number"));
    target.insert("min".into(), json!(spec.min));
    target.insert("max".into(), json!(spec.max));
    target.insert("step".into(), json!(1));
    target.remove("options");
}

#[cfg(test)]
mod tests {
    use super::number_delay_times;
    use serde_json::json;

    fn note_target() -> serde_json::Value {
        json!({
            "key": "mixer.buses.1.slot2.delay.timeNote",
            "label": "Time Note",
            "kind": "enum",
            "options": ["1/32T", "1/32", "1/16T", "1/16", "1/8T", "1/8"]
        })
    }

    #[test]
    fn old_delay_times_and_note_targets_take_numbers_once() {
        let mut document = json!({ "runtimeConfig": {
            "mixer": { "buses": [
                { "slot1": { "type": "delay",
                    "delay": { "timeMode": "note", "timeNote": "1/4", "timeMs": 250 } } },
                { "slot2": { "type": "reverb",
                    "reverb": { "decay": 0.5 },
                    "delay": { "timeMode": "ms", "timeNote": "1/16", "timeMs": 120 } } }
            ] },
            "faders": { "sliders": [{ "target": note_target(), "shiftTarget": note_target() }] },
            "layers": [{ "paramMods": { "x": [note_target()], "y": [note_target()] } }]
        }});
        number_delay_times(&mut document);
        let runtime = &document["runtimeConfig"];
        assert_eq!(
            runtime["mixer"]["buses"][0]["slot1"]["delay"],
            json!({ "timeMode": 1, "timeNote": 7, "timeMs": 250 })
        );
        assert_eq!(
            runtime["mixer"]["buses"][1]["slot2"]["delay"],
            json!({ "timeMode": 0, "timeNote": 3, "timeMs": 120 }),
            "a kept Delay block"
        );
        let numbered = json!({
            "key": "mixer.buses.1.slot2.delay.timeNote",
            "label": "Time Note",
            "kind": "number",
            "min": 0,
            "max": 11,
            "step": 1
        });
        let slider = &runtime["faders"]["sliders"][0];
        assert_eq!(slider["target"], numbered);
        assert_eq!(slider["shiftTarget"], numbered);
        assert_eq!(runtime["layers"][0]["paramMods"]["x"][0], numbered);
        assert_eq!(runtime["layers"][0]["paramMods"]["y"][0], numbered);

        let once = document.clone();
        number_delay_times(&mut document);
        assert_eq!(document, once, "a second pass changes nothing");
    }
}
