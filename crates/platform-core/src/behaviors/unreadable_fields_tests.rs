use super::{get_native_behavior, list_native_behavior_ids, unreadable_fields, NativeBehavior};
use crate::behavior::{BehaviorConfigItemType, BehaviorContext, DeviceInput};
use serde_json::{json, Value};

fn played_state(behavior: NativeBehavior) -> Value {
    let mut context = BehaviorContext::new();
    let mut state = behavior.init(Value::Null).unwrap();
    for (x, y) in [(0, 0), (3, 3), (7, 0), (2, 7), (5, 4)] {
        state = state.on_input(DeviceInput::GridPress { x, y }, &mut context);
        state = state.on_tick(&mut context);
    }
    state.serialize().unwrap()
}

/// What `behavior` reports unreadable in `data`, read as a config or as a saved state; `None`
/// when the read refuses `data` outright.
fn unreadable(behavior: NativeBehavior, data: &Value, restore: bool) -> Option<Vec<String>> {
    let state = if restore {
        behavior.deserialize(data.clone())
    } else {
        behavior.init(data.clone())
    };
    let state = state.ok()?;
    let loaded = state.serialize().unwrap();
    let menu = state.config_menu();
    Some(unreadable_fields(data, &loaded, &menu))
}

/// Each settings row's key with a value of another kind than the row takes.
fn wrong_kind_settings(behavior: NativeBehavior) -> Vec<(String, Value)> {
    let state = behavior.init(Value::Null).unwrap();
    state
        .config_menu()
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
            if let Some(fields) = unreadable(behavior, &config, false) {
                assert_eq!(fields, [key.as_str()], "{id} config {key}");
            }
            let mut edited = saved.clone();
            edited[key.as_str()] = wrong;
            if let Some(fields) = unreadable(behavior, &edited, true) {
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
            assert_eq!(restored.serialize().unwrap(), saved, "{id}");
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

#[test]
fn an_unreadable_last_item_the_read_left_out_is_unreadable() {
    let behavior = get_native_behavior("bounce").unwrap();
    let mut saved = played_state(behavior);
    saved["balls"].as_array_mut().unwrap().push(json!("x"));
    assert_eq!(
        unreadable(behavior, &saved, true),
        Some(vec!["balls".into()])
    );
}

#[test]
fn a_wrong_kind_page_row_of_a_single_page_sequencer_and_an_unknown_option_are_unreadable() {
    let sequencer = get_native_behavior("sequencer").unwrap();
    let mut saved = played_state(sequencer);
    assert!(saved.get("pagesX").is_none());
    saved["pagesX"] = json!("x");
    assert_eq!(
        unreadable(sequencer, &saved, true),
        Some(vec!["pagesX".into()])
    );
    let config = json!({ "advanceSteps": 2.5 });
    assert_eq!(
        unreadable(sequencer, &config, false),
        Some(vec!["advanceSteps".into()])
    );
    let keys = get_native_behavior("keys").unwrap();
    let config = json!({ "quantize": "bar" });
    assert_eq!(
        unreadable(keys, &config, false),
        Some(vec!["quantize".into()])
    );
}

/// Every value here differs from its default, so a field that took another one down with it shows.
#[test]
fn an_unreadable_field_of_a_game_or_a_pattern_loses_only_itself() {
    let ball = json!({ "x": 3, "y": 4, "vx": -1, "vy": 1 });
    let plan = json!({ "miss": true, "aim": 1 });
    let mut blocks = vec![true; 8];
    blocks[2] = false;
    let rows = json!([
        { "blocks": blocks, "hue": 2 },
        { "blocks": blocks, "hue": 1 },
        { "blocks": blocks, "hue": 0 },
    ]);
    let mut tiles = vec![false; 64];
    tiles[9] = true;
    let saves = [
        (
            "pong",
            json!({
                "ball": ball, "paddles": [0, 1], "plan": plan, "score": [3, 5], "servePause": 1,
                "serveDir": -1, "cpuSkillPct": 40, "paddleSize": 2, "colorScheme": "lawn",
            }),
        ),
        (
            "blockout",
            json!({
                "rows": rows, "paddle": 4, "ball": ball, "plan": plan, "servePause": 1,
                "rowsCleared": 7, "cpuSkillPct": 40, "startRows": 3, "rowSpawn": "stable",
            }),
        ),
        (
            "groove",
            json!({
                "kind": "groove", "tiles": tiles, "phase": 9, "densityPct": 55,
                "variationPct": 20, "cycleLength": 12, "pattern": 77,
                "edits": [{ "row": 2, "step": 3, "on": true }],
            }),
        ),
    ];
    for (id, saved) in saves {
        let behavior = get_native_behavior(id).unwrap();
        let load = |data: &Value| {
            let state = behavior.deserialize(data.clone()).unwrap();
            state.serialize().unwrap()
        };
        assert_eq!(load(&saved), saved, "{id}");
        for key in saved.as_object().unwrap().keys() {
            let mut edited = saved.clone();
            edited[key.as_str()] = json!("x");
            // A pattern's kind comes with its layer, and a world without edits saves none to compare.
            let named = (key != "kind" && key != "edits").then(|| key.clone());
            assert_eq!(
                unreadable(behavior, &edited, true),
                Some(named.into_iter().collect()),
                "{id} names {key}"
            );
            let mut loaded = load(&edited);
            loaded[key.as_str()] = saved[key.as_str()].clone();
            assert_eq!(loaded, saved, "{id} without {key}");
        }
    }
}
