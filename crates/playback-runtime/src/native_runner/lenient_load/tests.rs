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
        build["behaviorConfig"]["spawnStep"] = json!("x");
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
        &build["behaviorConfig"]["spawnStep"],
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
    let mut runner = loaded(|build| build["behaviorConfig"]["spawnStep"] = json!(5));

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
    assert_eq!(saved_spawn_step(&payload), (&Value::Null, &json!(0)));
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
    assert_eq!(saved_spawn_step(&patch), (&Value::Null, &json!(0)));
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
        build["behaviorConfig"] = json!({ "pagesX": "x" });
        build["savedState"] = Value::Null;
    });

    assert!(!runner.auto_save_default);
    let lines = popup_lines(&runner).expect("lenient load popup").join(" ");
    assert!(lines.contains("L1 sequencer: Pages X"), "{lines}");
}
