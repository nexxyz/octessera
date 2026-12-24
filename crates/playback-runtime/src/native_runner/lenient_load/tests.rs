use super::super::tests::device_input;
use super::super::{split_system_patch_documents, NativeRunnerConfig};
use super::*;
use crate::native_menu::PlatformAction;
use crate::runtime::CoreRunner;
use crate::{HostMessage, RuntimePlatformEffect, RuntimePlatformRequest, RuntimeStoreResult};
use serde_json::{json, Value};
use std::time::{Duration, Instant};

/// A runner with Auto Save on that has loaded its own patch, with `edit` applied to the patch's
/// first layer's build first.
fn loaded(edit: impl FnOnce(&mut Value)) -> NativeRunner {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.auto_save_default = true;
    let mut patch = split_system_patch_documents(&runner.config_payload())
        .unwrap()
        .patch;
    edit(&mut patch["runtimeConfig"]["layers"][0]["build"]);
    runner
        .apply_store_result(RuntimeStoreResult::LoadDefaultResult {
            payload: Some(patch),
        })
        .unwrap();
    runner
}

fn wrong_spawn_step() -> NativeRunner {
    loaded(|build| {
        assert_eq!(build["behaviorId"], "life");
        build["life"]["spawnStep"] = json!("x");
    })
}

fn popup_lines(runner: &NativeRunner) -> Option<&[String]> {
    let popup = runner.display.help_popup.as_ref()?;
    (popup.title == LENIENT_LOAD_TITLE).then_some(popup.lines.as_slice())
}

/// The patch an autosave writes once its delay is over, if one is written.
fn autosave(runner: &mut NativeRunner) -> Option<Value> {
    runner.mark_fast_autosave_dirty();
    runner.pending.pending_autosave_payload_due_at =
        Some(Instant::now() - Duration::from_millis(1));
    runner
        .flush_due_persistence_music_first()
        .unwrap()
        .into_iter()
        .find_map(|message| match message {
            crate::RunnerMessage::PlatformEffects { effects } => {
                effects.into_iter().find_map(|effect| match effect {
                    RuntimePlatformEffect::StoreSaveDefault { payload, .. } => Some(payload),
                    _ => None,
                })
            }
            _ => None,
        })
}

fn saved_spawn_step(patch: &Value) -> (&Value, &Value) {
    let build = &patch["runtimeConfig"]["layers"][0]["build"];
    (
        &build["life"]["spawnStep"],
        &build["savedState"]["spawnStep"],
    )
}

#[test]
fn a_wrong_kind_behavior_field_turns_auto_save_off_and_names_the_field() {
    let mut runner = wrong_spawn_step();

    assert!(!runner.auto_save_default);
    assert_eq!(
        runner.menu.value_for_key("autoSaveDefault").as_deref(),
        Some("false")
    );
    let lines = popup_lines(&runner).expect("lenient load popup").join(" ");
    assert!(lines.contains("L1 life: Step"), "{lines}");
    assert!(lines.contains("Auto Save is off now"), "{lines}");
    assert!(lines.contains("System > Saves."), "{lines}");
    assert!(runner.pending.lenient_load_fields.is_empty());
    assert_eq!(autosave(&mut runner), None);
}

#[test]
fn a_lenient_load_saves_auto_save_off_and_leaves_reboot_allowed() {
    let mut runner = wrong_spawn_step();
    let effect = runner
        .outbox
        .drain_platform_effects()
        .into_iter()
        .find(|effect| matches!(effect, RuntimePlatformEffect::StoreSaveSystem { .. }))
        .expect("System save of Auto Save off");
    let RuntimePlatformEffect::StoreSaveSystem { payload } = &effect else {
        unreachable!()
    };
    assert_eq!(payload["runtimeConfig"]["autoSaveDefault"], false);

    let request = RuntimePlatformRequest::new(effect, "lenient-system-save".into(), None);
    runner.register_platform_request(&request);
    runner
        .send(HostMessage::RuntimeResult {
            result: RuntimeStoreResult::SaveSystemResult { ok: true }
                .with_identity(request.request_id, request.revision),
        })
        .unwrap();
    assert_eq!(runner.reboot_blocked_by_pending_saves(), None);
}

#[test]
fn a_clean_load_keeps_auto_save_and_shows_no_popup() {
    let mut runner = loaded(|build| build["life"]["spawnStep"] = json!(5));

    assert!(runner.auto_save_default);
    assert!(runner.display.help_popup.is_none());
    let patch = autosave(&mut runner).expect("autosave");
    assert_eq!(saved_spawn_step(&patch).1, 5);
}

#[test]
fn a_manual_save_after_a_lenient_load_writes_the_default_over_the_field() {
    let mut runner = wrong_spawn_step();
    let Some(RuntimePlatformEffect::StoreSaveDefault { payload, .. }) = runner
        .platform_effect_for_action(&PlatformAction::DefaultSave)
        .unwrap()
    else {
        panic!("expected Save Default");
    };
    assert_eq!(saved_spawn_step(&payload), (&json!(0), &json!(0)));
}

#[test]
fn turning_auto_save_back_on_saves_again() {
    let mut runner = wrong_spawn_step();
    device_input(
        &mut runner,
        json!({ "type": "encoder_press", "id": "main" }),
    );
    assert!(runner.display.help_popup.is_none());

    assert!(runner.menu.focus_item_key("autoSaveDefault"));
    for input in [
        json!({ "type": "encoder_press", "id": "main" }),
        json!({ "type": "encoder_turn", "delta": 1, "id": "main" }),
        json!({ "type": "encoder_press", "id": "main" }),
    ] {
        device_input(&mut runner, input);
    }
    assert!(runner.auto_save_default);
    let patch = autosave(&mut runner).expect("autosave after turning it back on");
    assert_eq!(saved_spawn_step(&patch), (&json!(0), &json!(0)));
}

#[test]
fn the_popup_waits_behind_missing_samples_and_follows_it() {
    let mut runner = wrong_spawn_step();
    runner.instruments[1].sample_paths[0] = Some("userdata/gone.wav".into());
    runner.apply_missing_samples(None, &["userdata/gone.wav".into()]);
    assert!(popup_lines(&runner).is_none());

    runner.dismiss_help_popup();
    assert!(popup_lines(&runner).is_some());
    runner.dismiss_help_popup();
    assert!(runner.display.help_popup.is_none());
}

#[test]
fn the_released_store_and_the_shipped_defaults_load_cleanly() {
    let fixture = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/saved_stores/v0.8.15/default.patch.json");
    let released: Value = serde_json::from_str(&std::fs::read_to_string(fixture).unwrap()).unwrap();
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.auto_save_default = true;
    runner
        .apply_store_result(RuntimeStoreResult::LoadDefaultResult {
            payload: Some(released),
        })
        .unwrap();
    assert!(runner.auto_save_default, "released store");
    assert!(popup_lines(&runner).is_none(), "released store");

    for (name, full) in [
        ("pi defaults", crate::pi_default_config()),
        ("desktop defaults", crate::desktop_default_config()),
    ] {
        let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
        runner.apply_config_payload(full).unwrap();
        assert!(popup_lines(&runner).is_none(), "{name}");
        assert!(runner.pending.lenient_load_fields.is_empty(), "{name}");
    }
}

#[test]
fn a_wrong_kind_sequencer_page_row_turns_auto_save_off_and_names_the_row() {
    let runner = loaded(|build| {
        build["behaviorId"] = json!("sequencer");
        build["sequencer"] = json!({ "pagesX": "x" });
        build["savedState"] = Value::Null;
    });

    assert!(!runner.auto_save_default);
    let lines = popup_lines(&runner).expect("lenient load popup").join(" ");
    assert!(lines.contains("L1 sequencer: Pages X"), "{lines}");
}

/// Loads `field` of `behavior_id` as a word no row offers, held in the build's `place`.
fn loaded_with_unknown_word(behavior_id: &str, field: &str, place: &str) -> NativeRunner {
    loaded(|build| {
        build["behaviorId"] = json!(behavior_id);
        build["savedState"] = Value::Null;
        build[place] = json!({ field: "bar" });
    })
}

#[test]
fn a_word_no_option_row_offers_loads_and_names_the_row_for_every_behavior() {
    let mut checked = Vec::new();
    for id in platform_core::list_native_behavior_ids() {
        let behavior = platform_core::get_native_behavior(id).unwrap();
        let state = behavior.init(Value::Null).unwrap();
        let rows = behavior.config_menu(&state).unwrap().unwrap_or_default();
        for row in rows.iter().filter(|row| row.options.is_some()) {
            for place in [id, "savedState"] {
                let runner = loaded_with_unknown_word(id, &row.key, place);
                let at = format!("{id} {place} {}", row.key);
                assert!(!runner.auto_save_default, "{at}");
                let lines = popup_lines(&runner).expect(&at).join(" ");
                assert!(lines.contains(&row.label), "{at}: {lines}");
            }
            checked.push(*id);
        }
    }
    assert!(checked.contains(&"keys"), "{checked:?}");
}

#[test]
fn an_unknown_keys_quantize_plays_and_saves_as_the_default() {
    for place in ["keys", "savedState"] {
        let runner = loaded_with_unknown_word("keys", "quantize", place);
        let saved = runner.config_payload();
        let build = &saved["runtimeConfig"]["layers"][0]["build"];
        assert_eq!(build["keys"]["quantize"], "immediate", "{place}");
        assert_eq!(build["savedState"]["quantize"], "immediate", "{place}");
    }
}

/// Every row of a behavior the layer remembers but does not play, as a word no row takes.
#[test]
fn a_remembered_behaviors_unreadable_rows_are_named_and_dropped_as_the_played_ones() {
    for id in platform_core::list_native_behavior_ids() {
        let behavior = platform_core::get_native_behavior(id).unwrap();
        let state = behavior.init(Value::Null).unwrap();
        let mut rows = behavior.config_menu(&state).unwrap().unwrap_or_default();
        rows.retain(|row| row.item_type != platform_core::BehaviorConfigItemType::Action);
        if rows.is_empty() {
            continue;
        }
        let words = rows.iter().map(|row| (row.key.clone(), json!("bar")));
        let mut runner = loaded(|build| {
            build["behaviorId"] = json!(if *id == "life" { "keys" } else { "life" });
            build["savedState"] = Value::Null;
            build[*id] = Value::Object(words.collect());
        });
        assert!(!runner.auto_save_default, "{id}");
        let lines = popup_lines(&runner).expect(id).join(" ");
        for row in &rows {
            let name = lenient_field_name(0, behavior, &rows, &row.key);
            assert!(lines.contains(&name), "{name}: {lines}");
        }
        let saved = runner.config_payload();
        let block = &saved["runtimeConfig"]["layers"][0]["build"][*id];
        assert_eq!(*block, json!({}), "{id}");

        runner.dismiss_help_popup();
        super::super::tests::select_behavior(&mut runner, id);
        let world = runner.active_engine().state().full_state().unwrap();
        let fresh = super::super::behavior_settings::behavior_default_settings(id);
        for row in &rows {
            assert_eq!(world.get(&row.key), fresh.get(&row.key), "{id} {}", row.key);
        }
    }
}

/// A Looper's Length or mode of the wrong kind takes its default, by the rule every behavior's
/// settings follow, and a Length outside its row is moved into it without a notice.
#[test]
fn a_loopers_corrupt_length_and_mode_load_by_the_general_rule() {
    let looper = |field: &str, value: Value| {
        loaded(|build| {
            build["behaviorId"] = json!("looper");
            build["savedState"] = json!({ "lengthSteps": 8, "mode": "play" });
            build["looper"] = json!({ field: value });
        })
    };
    for (field, value, row, default) in [
        ("lengthSteps", json!("x"), "Length", json!(16)),
        ("lengthSteps", json!(8.5), "Length", json!(16)),
        ("mode", json!(7), "mode", json!("overdub")),
    ] {
        let runner = looper(field, value.clone());
        assert!(!runner.auto_save_default, "{field} {value}");
        let lines = popup_lines(&runner).expect(field).join(" ");
        assert!(lines.contains(&format!("L1 looper: {row}")), "{lines}");
        let world = runner.active_engine().serialized_state().unwrap();
        assert_eq!(world[field], default, "{field} {value}");
    }
    for (length, loaded) in [(-3, 1), (99, 64)] {
        let runner = looper("lengthSteps", json!(length));
        assert!(runner.auto_save_default, "{length}");
        assert!(popup_lines(&runner).is_none(), "{length}");
        let world = runner.active_engine().serialized_state().unwrap();
        assert_eq!(world["lengthSteps"], loaded, "{length}");
    }
}
