//! A behavior's Load Defaults row, over every behavior: it changes only the settings that differ from
//! their defaults, so on an untouched layer it changes nothing, and after edits the world takes
//! in place it keeps the world and says so.

use super::in_place_menu_actions::{confirm_key, press_key};
use super::*;
use platform_core::BehaviorConfigItemType;

fn world(runner: &NativeRunner) -> Value {
    runner.serialized_state_for_layer(0).unwrap()
}

fn setting(runner: &NativeRunner, field: &str) -> Option<Value> {
    let state = runner.layers[0].engine.state().full_state().unwrap();
    platform_core::world_setting(&state, field).cloned()
}

/// A setting and a value other than its default that the running world takes in place, or with
/// `in_place` false one it can't take.
fn edit(runner: &NativeRunner, defaults: &Value, in_place: bool) -> Option<(String, Value)> {
    let engine = &runner.layers[0].engine;
    let state = engine.state();
    let rows = engine.behavior().config_menu(state).ok().flatten()?;
    rows.into_iter()
        .filter(|row| row.item_type != BehaviorConfigItemType::Action)
        .find_map(|row| {
            let default = defaults.get(&row.key)?;
            let candidates = match row.item_type {
                BehaviorConfigItemType::Number => {
                    let step = i64::from(row.step.unwrap_or(1).max(1));
                    let number = default.as_i64()?;
                    vec![json!(number + step), json!(number - step)]
                }
                BehaviorConfigItemType::Enum => row.options?.into_iter().map(Value::from).collect(),
                _ => vec![json!(!default.as_bool()?)],
            };
            candidates
                .into_iter()
                .filter_map(|value| state.fit_setting(&row.key, &value))
                .find(|value| {
                    value != default && state.takes_setting_in_place(&row.key, value) == in_place
                })
                .map(|value| (row.key.clone(), value))
        })
}

fn confirm_text(runner: &NativeRunner) -> String {
    runner
        .display
        .confirm_dialog
        .as_ref()
        .map(|dialog| dialog.lines.join(" "))
        .unwrap_or_default()
}

#[test]
fn defaults_keeps_the_world_of_every_behavior_untouched_or_edited_in_place() {
    for behavior in platform_core::list_native_behavior_ids()
        .iter()
        .filter(|behavior| **behavior != "none")
    {
        let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
        runner.active_layer_index = 0;
        select_behavior(&mut runner, behavior);
        // A world that has played a little: a restart would lose this.
        for (x, y) in [(2, 3), (5, 1)] {
            let _ = runner.layers[0]
                .engine
                .on_input(DeviceInput::GridPress { x, y });
        }
        runner.rebuild_menu();
        let defaults = super::super::behavior_settings::behavior_default_settings(behavior);
        let row = runner.menu.item_for_key("behavior.typeDefaults");
        assert_eq!(row.is_some(), defaults != json!({}), "{behavior}");
        if row.is_none() {
            continue;
        }
        let untouched = world(&runner);
        press_key(&mut runner, "behavior.typeDefaults");
        assert!(
            confirm_text(&runner).contains("The world stays."),
            "{behavior}: {}",
            confirm_text(&runner)
        );
        runner.display.confirm_dialog = None;
        confirm_key(&mut runner, "behavior.typeDefaults");
        assert_eq!(
            world(&runner),
            untouched,
            "{behavior}: Defaults on its defaults"
        );

        let Some((field, edited)) = edit(&runner, &defaults, true) else {
            continue;
        };
        runner
            .apply_layer_behavior_config_deltas(0, &[(field.clone(), edited.clone())])
            .unwrap();
        let before = world(&runner);
        confirm_key(&mut runner, "behavior.typeDefaults");
        let after = world(&runner);
        assert_eq!(
            setting(&runner, &field).as_ref(),
            defaults.get(&field),
            "{behavior}.{field} back at its default"
        );
        for (key, value) in after.as_object().unwrap() {
            if before.get(key) != Some(value) {
                assert!(
                    before.get(key) == Some(&edited) && Some(value) == defaults.get(&field),
                    "{behavior}: Defaults after an in-place {field} edit changed {key}"
                );
            }
        }
    }
}

#[test]
fn defaults_after_a_setting_the_world_cannot_take_says_what_restarts_and_does_so() {
    let mut checked = Vec::new();
    for behavior in platform_core::list_native_behavior_ids()
        .iter()
        .filter(|behavior| **behavior != "none")
    {
        let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
        runner.active_layer_index = 0;
        select_behavior(&mut runner, behavior);
        let defaults = super::super::behavior_settings::behavior_default_settings(behavior);
        let Some((field, edited)) = edit(&runner, &defaults, false) else {
            continue;
        };
        runner
            .apply_layer_behavior_config_deltas(0, &[(field.clone(), edited)])
            .unwrap();
        runner.rebuild_menu();
        press_key(&mut runner, "behavior.typeDefaults");
        assert!(
            confirm_text(&runner).ends_with("The world restarts."),
            "{behavior}.{field}: {}",
            confirm_text(&runner)
        );
        runner.display.confirm_dialog = None;
        let rebuilds = runner.layer_behavior_rebuilds;
        confirm_key(&mut runner, "behavior.typeDefaults");
        assert!(
            runner.layer_behavior_rebuilds > rebuilds,
            "{behavior} restarts"
        );
        assert_eq!(
            setting(&runner, &field).as_ref(),
            defaults.get(&field),
            "{behavior}.{field} back at its default"
        );
        checked.push(*behavior);
    }
    assert!(
        checked.contains(&"blockout") && checked.contains(&"keys"),
        "{checked:?}"
    );
}

#[test]
fn sequencer_defaults_goes_back_to_one_page_and_keeps_every_drawn_page() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.active_layer_index = 0;
    select_behavior(&mut runner, "sequencer");
    runner
        .apply_layer_behavior_config_deltas(
            0,
            &[
                ("pagesX".into(), json!(2)),
                ("advanceSteps".into(), json!(4)),
            ],
        )
        .unwrap();
    grid_tap(&mut runner, 0, 0);
    let page = |runner: &mut NativeRunner, x: i64| {
        runner
            .apply_layer_behavior_config_deltas(0, &[("pageX".into(), json!(x))])
            .unwrap();
    };
    page(&mut runner, 2);
    grid_tap(&mut runner, 3, 0);
    page(&mut runner, 1);
    runner.rebuild_menu();
    press_key(&mut runner, "behavior.typeDefaults");
    let dialog = runner.display.confirm_dialog.as_ref().unwrap();
    assert!(dialog.lines.len() <= super::super::OLED_BODY_ROWS - dialog.options.len());
    assert_eq!(
        dialog.lines.join(" "),
        "L1 sequencer settings to defaults? The world stays."
    );
    runner.display.confirm_dialog = None;
    confirm_key(&mut runner, "behavior.typeDefaults");

    for (field, default) in [("pagesX", 1), ("pagesY", 1), ("pageX", 1), ("pageY", 1)] {
        assert_eq!(setting(&runner, field), Some(json!(default)), "{field}");
    }
    assert_eq!(setting(&runner, "advanceSteps"), Some(json!(0)));
    let tiles = world(&runner)["tiles"].clone();
    assert_eq!(
        (tiles[0].clone(), tiles[3].clone()),
        (json!(true), json!(false))
    );

    runner
        .apply_layer_behavior_config_deltas(0, &[("pagesX".into(), json!(2))])
        .unwrap();
    page(&mut runner, 2);
    let tiles = world(&runner)["tiles"].clone();
    assert_eq!(
        (tiles[0].clone(), tiles[3].clone()),
        (json!(false), json!(true))
    );
}

#[test]
fn a_patch_saves_every_setting_of_the_behavior_a_layer_plays_but_prepare() {
    for behavior in platform_core::list_native_behavior_ids()
        .iter()
        .filter(|behavior| **behavior != "none")
    {
        let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
        runner.active_layer_index = 0;
        select_behavior(&mut runner, behavior);
        let payload = runner.config_payload();
        let patch = crate::split_system_patch_documents(&payload).unwrap().patch;
        let block = &patch["runtimeConfig"]["layers"][0]["build"][*behavior];
        assert!(block.is_object(), "{behavior}: {block}");
        let engine = &runner.layers[0].engine;
        let rows = engine
            .behavior()
            .config_menu(engine.state())
            .unwrap()
            .unwrap_or_default();
        for row in rows
            .iter()
            .filter(|row| row.item_type != BehaviorConfigItemType::Action)
        {
            assert_eq!(
                block.get(&row.key).is_some(),
                row.key != platform_core::PREPARE,
                "{behavior} saves {}: {block}",
                row.key
            );
        }
    }
}

#[test]
fn the_defaults_question_follows_a_modulated_setting_that_restarts_the_world() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.active_layer_index = 0;
    select_behavior(&mut runner, "twinkle");
    runner.rebuild_menu();
    press_key(&mut runner, "behavior.typeDefaults");
    assert!(confirm_text(&runner).ends_with("The world stays."));
    let defaults = super::super::behavior_settings::behavior_default_settings("twinkle");
    let default = defaults["pattern"].clone();

    runner
        .apply_layer_behavior_config_deltas_from_modulation(0, &[("pattern".into(), json!(5))])
        .unwrap();
    assert!(
        confirm_text(&runner).ends_with("The world restarts."),
        "{}",
        confirm_text(&runner)
    );
    runner
        .apply_layer_behavior_config_deltas_from_modulation(0, &[("pattern".into(), default)])
        .unwrap();
    assert!(confirm_text(&runner).ends_with("The world stays."));
}

/// A pattern's Defaults restart keeps the tiles pressed by hand unless it also puts Cycle back,
/// which moves where they repeat; the question says so only when there are some.
#[test]
fn pattern_defaults_says_whether_the_pressed_edits_stay() {
    for (pressed, cycle_edited, says) in [
        (true, false, "The world restarts; your edits stay."),
        (true, true, "The world restarts."),
        (false, false, "The world restarts."),
    ] {
        let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
        runner.active_layer_index = 0;
        select_behavior(&mut runner, "euclid");
        let defaults = super::super::behavior_settings::behavior_default_settings("euclid");
        let mut deltas = vec![(
            "pattern".to_string(),
            json!(defaults["pattern"].as_i64().unwrap() + 1),
        )];
        if cycle_edited {
            deltas.push((
                "cycleLength".into(),
                json!(defaults["cycleLength"].as_i64().unwrap() + 1),
            ));
        }
        runner
            .apply_layer_behavior_config_deltas(0, &deltas)
            .unwrap();
        if pressed {
            grid_tap(&mut runner, 2, 3);
        }
        let edits = world(&runner)["edits"].clone();
        let has_edits = edits.as_array().is_some_and(|edits| !edits.is_empty());
        assert_eq!(has_edits, pressed, "{edits}");
        runner.rebuild_menu();
        press_key(&mut runner, "behavior.typeDefaults");
        let dialog = runner.display.confirm_dialog.as_ref().unwrap();
        assert!(dialog.lines.len() <= super::super::OLED_BODY_ROWS - dialog.options.len());
        assert!(
            confirm_text(&runner).ends_with(says),
            "{}",
            confirm_text(&runner)
        );
        runner.display.confirm_dialog = None;
        confirm_key(&mut runner, "behavior.typeDefaults");

        let after = world(&runner)["edits"].clone();
        if cycle_edited {
            assert!(after.as_array().is_none_or(Vec::is_empty), "{after}");
        } else {
            assert_eq!(after, edits);
        }
    }
}

/// A setting turned by an action that has no row of its own (Flip Field, Shift Wind, Relocate
/// Food) goes back to its default with the rest.
#[test]
fn defaults_puts_back_a_setting_an_action_turned() {
    for (behavior, action, field) in [
        ("ising", "flipField", "fieldSign"),
        ("sand_ripples", "shiftWind", "windDir"),
        ("physarum", "relocateFood", "foodPattern"),
    ] {
        let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
        runner.active_layer_index = 0;
        select_behavior(&mut runner, behavior);
        runner.rebuild_menu();
        let default = setting(&runner, field);
        press_key(&mut runner, &format!("layers.0.build.{behavior}.{action}"));
        assert_ne!(
            setting(&runner, field),
            default,
            "{behavior}: {action} turns {field}"
        );
        runner.display.toast = None;
        press_key(&mut runner, "behavior.typeDefaults");
        runner.display.confirm_dialog = None;
        confirm_key(&mut runner, "behavior.typeDefaults");
        let toast = runner
            .display
            .toast
            .as_ref()
            .map(|toast| toast.message.clone());
        assert!(
            toast
                .as_deref()
                .is_some_and(|toast| toast.starts_with("Defaults loaded: ")),
            "{behavior}: {toast:?}"
        );
        assert_eq!(
            setting(&runner, field),
            default,
            "{behavior}.{field} back at its default"
        );
        assert_eq!(
            runner.layer_behavior_config(0).get(field),
            default.as_ref(),
            "{behavior}: the kept config follows"
        );
    }
}

/// The live paddle height of a Pong world: the fewer lit tiles of its two paddle columns, as the
/// ball lights at most one of them.
fn paddle_height(runner: &NativeRunner) -> Value {
    let tiles = runner.layers[0].engine.model().unwrap().tiles;
    let lit = |x| {
        (0..GRID_HEIGHT)
            .filter(|&y| tiles[platform_core::grid_index(x, y)])
            .count()
    };
    json!(lit(0).min(lit(GRID_WIDTH - 1)))
}

/// A count or size set while the transport is stopped waits for the world's next step; Defaults
/// puts it back all the same, so the world does not grow to it after: the live count (Pong's
/// paddle height) is the world's default after its next step.
#[test]
fn defaults_puts_back_a_count_still_waiting_for_its_step() {
    use super::audio_restart_persistence::{enter_edit, press, turn};
    for (behavior, field) in [
        ("lava_lamp", "blobCount"),
        ("physarum", "agentCount"),
        ("boids", "flockSize"),
        ("orbit", "particleCount"),
        ("pong", "paddleSize"),
    ] {
        let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
        runner.active_layer_index = 0;
        select_behavior(&mut runner, behavior);
        runner.rebuild_menu();
        let default = setting(&runner, field);
        let key = format!("layers.0.build.{behavior}.{field}");
        enter_edit(&mut runner, &key);
        turn(&mut runner, 1);
        let asked = runner.menu.number_for_key(&key).map(Value::from);
        press(&mut runner);
        assert_ne!(asked, default, "{behavior}");
        assert_eq!(setting(&runner, field), asked, "{behavior} reads as asked");

        press_key(&mut runner, "behavior.typeDefaults");
        runner.display.confirm_dialog = None;
        confirm_key(&mut runner, "behavior.typeDefaults");
        runner.layers[0].engine.tick().unwrap();

        assert_eq!(setting(&runner, field), default, "{behavior}");
        let live = match behavior {
            "pong" => paddle_height(&runner),
            _ => world(&runner)["activeCount"].clone(),
        };
        assert_eq!(Some(live), default, "{behavior} live after its step");
    }
}
