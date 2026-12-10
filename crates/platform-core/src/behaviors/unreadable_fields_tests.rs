use super::{get_native_behavior, list_native_behavior_ids, unreadable_fields, NativeBehavior};
use crate::behavior::{BehaviorConfigItemType, BehaviorContext, DeviceInput};
use serde_json::{json, Value};

fn played_state(behavior: NativeBehavior) -> Value {
    let mut context = BehaviorContext::new();
    let mut state = behavior.init(Value::Null).unwrap();
    for (x, y) in [(0, 0), (3, 3), (7, 0), (2, 7), (5, 4)] {
        state = behavior
            .on_input(state, DeviceInput::GridPress { x, y }, &mut context)
            .unwrap();
        state = behavior.on_tick(state, &mut context).unwrap();
    }
    behavior.serialize(&state).unwrap()
}

/// What `behavior` reports unreadable in `data`, read as a config or as a saved state; `None`
/// when the read refuses `data` outright.
fn unreadable(behavior: NativeBehavior, data: &Value, restore: bool) -> Option<Vec<String>> {
    let loaded = loaded(behavior, data, restore)?;
    Some(unreadable_fields(data, &loaded))
}

fn loaded(behavior: NativeBehavior, data: &Value, restore: bool) -> Option<Value> {
    let state = if restore {
        behavior.deserialize(data.clone())
    } else {
        behavior.init(data.clone())
    };
    Some(behavior.serialize(&state.ok()?).unwrap())
}

/// `unreadable`, or `None` as well when the loaded state does not hold `key`, which
/// `unreadable_fields` then cannot check: a single-page Sequencer saves without its page rows.
fn unreadable_held(
    behavior: NativeBehavior,
    data: &Value,
    restore: bool,
    key: &str,
) -> Option<Vec<String>> {
    let loaded = loaded(behavior, data, restore)?;
    loaded.get(key)?;
    Some(unreadable_fields(data, &loaded))
}

/// Each settings row's key with a value of another kind than the row takes.
fn wrong_kind_settings(behavior: NativeBehavior) -> Vec<(String, Value)> {
    let state = behavior.init(Value::Null).unwrap();
    behavior
        .config_menu(&state)
        .unwrap()
        .unwrap_or_default()
        .into_iter()
        .filter_map(|item| {
            let wrong = match item.item_type {
                BehaviorConfigItemType::Action => return None,
                BehaviorConfigItemType::Enum => json!(7),
                BehaviorConfigItemType::Number | BehaviorConfigItemType::Bool => json!("x"),
            };
            Some((item.key, wrong))
        })
        .collect()
}

#[test]
fn a_played_save_and_an_empty_config_read_back_with_nothing_unreadable() {
    for id in list_native_behavior_ids() {
        let behavior = get_native_behavior(id).unwrap();
        let saved = played_state(behavior);
        assert_eq!(
            unreadable(behavior, &saved, true),
            Some(vec![]),
            "{id} save"
        );
        assert_eq!(
            unreadable(behavior, &saved, false),
            Some(vec![]),
            "{id} as config"
        );
        assert_eq!(
            unreadable(behavior, &json!({}), false),
            Some(vec![]),
            "{id} config"
        );
    }
}

#[test]
fn a_settings_row_of_the_wrong_kind_is_named_in_a_config_and_in_a_save() {
    let mut checked = 0;
    for id in list_native_behavior_ids() {
        let behavior = get_native_behavior(id).unwrap();
        let saved = played_state(behavior);
        for (key, wrong) in wrong_kind_settings(behavior) {
            let config = json!({ key.as_str(): wrong.clone() });
            if let Some(fields) = unreadable_held(behavior, &config, false, &key) {
                assert_eq!(fields, [key.as_str()], "{id} config {key}");
            }
            let mut edited = saved.clone();
            edited[key.as_str()] = wrong;
            if let Some(fields) = unreadable_held(behavior, &edited, true, &key) {
                assert_eq!(fields, [key.as_str()], "{id} save {key}");
            }
            checked += 1;
        }
    }
    assert!(checked > 100, "checked {checked}");
}

#[test]
fn a_played_save_saves_back_unchanged_and_loads_with_any_one_field_of_the_wrong_kind() {
    let mut refused = Vec::new();
    for id in list_native_behavior_ids() {
        let behavior = get_native_behavior(id).unwrap();
        let saved = played_state(behavior);
        if *id != "keys" {
            let restored = behavior.deserialize(saved.clone()).unwrap();
            assert_eq!(behavior.serialize(&restored).unwrap(), saved, "{id}");
        }
        for key in saved.as_object().unwrap().keys() {
            let mut edited = saved.clone();
            edited[key.as_str()] = json!("bogus");
            if behavior.deserialize(edited).is_err() {
                refused.push(format!("{id} {key}"));
            }
        }
    }
    assert!(refused.is_empty(), "{refused:?}");
}

#[test]
fn a_fraction_for_a_whole_number_and_a_wrong_kind_grid_item_are_unreadable() {
    let behavior = get_native_behavior("life").unwrap();
    let mut saved = played_state(behavior);
    saved["spawnStep"] = json!(2.5);
    saved["cells"][3] = json!("x");
    let mut fields = unreadable(behavior, &saved, true).unwrap();
    fields.sort();
    assert_eq!(fields, ["cells", "spawnStep"]);
}
