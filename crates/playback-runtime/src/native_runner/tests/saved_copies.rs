use super::patch_overlay::patch_with;
use super::*;

fn press(runner: &mut NativeRunner) -> Vec<RunnerMessage> {
    device_input(runner, json!({ "type": "encoder_press", "id": "main" }))
}

fn effects(messages: &[RunnerMessage]) -> Vec<RuntimePlatformEffect> {
    messages
        .iter()
        .flat_map(|message| match message {
            RunnerMessage::PlatformEffects { effects } => effects.clone(),
            _ => Vec::new(),
        })
        .collect()
}

fn list_result(copies: &[(&str, &str)]) -> HostMessage {
    HostMessage::RuntimeResult {
        result: RuntimeStoreResult::ListSavedCopiesResult {
            copies: copies
                .iter()
                .map(|(id, label)| (id.to_string(), label.to_string()))
                .collect(),
        },
    }
}

#[test]
fn a_saved_copy_is_listed_confirmed_and_loaded_as_the_whole_patch() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.skip_startup_splash();
    runner.display.ui.display_brightness = 3;
    runner.menu.open_labels(&["System", "Maintenance"]);
    runner.menu.select_label("Saved Copies");
    assert_eq!(
        effects(&press(&mut runner)),
        vec![RuntimePlatformEffect::StoreListSavedCopies]
    );

    runner
        .send(list_result(&[
            ("recovery", "Recovery Copy"),
            ("bak-300", "Bak 12-14 14:05:00"),
            ("bak-200", "Bak 12-14 09:30:00"),
        ]))
        .unwrap();
    assert!(runner.menu.focus_item_key("savedCopy.load.bak-300"));
    assert!(runner.menu.focus_item_key("savedCopy.load.recovery"));
    runner.menu.select_label("Bak 12-14 09:30:00");
    let confirmation = press(&mut runner);
    assert_eq!(
        snapshot_from(&confirmation)["display"]["title"],
        "Confirm Load"
    );
    assert!(effects(&confirmation).is_empty());
    let dialog = runner.display.confirm_dialog.as_ref().unwrap();
    let text = dialog.lines.join(" ");
    assert!(text.starts_with("Load Bak 12-14 09:30:00? "));
    assert!(!text.contains("bak-200"));

    runner.display.confirm_dialog.as_mut().unwrap().cursor = 1;
    assert_eq!(
        effects(&press(&mut runner)),
        vec![RuntimePlatformEffect::StoreLoadSavedCopy {
            name: "bak-200".into()
        }]
    );

    runner
        .send(HostMessage::RuntimeResult {
            result: RuntimeStoreResult::LoadSavedCopyResult {
                name: "bak-200".into(),
                payload: Some(patch_with(
                    &runner,
                    json!({
                        "runtimeConfig": {
                            "activeBehavior": "sequencer",
                            "layers": [{ "build": { "behaviorId": "sequencer" } }],
                            "displayBrightness": 15
                        }
                    }),
                )),
            },
        })
        .unwrap();

    assert_eq!(runner.active_behavior().id(), "sequencer");
    assert_eq!(runner.display.ui.display_brightness, 3);
    assert_eq!(runner.patch_store.current_preset_name, None);
    assert_eq!(
        runner
            .display
            .toast
            .as_ref()
            .map(|toast| toast.message.as_str()),
        Some("Copy loaded")
    );
}

#[test]
fn a_newer_backup_in_between_does_not_change_which_copy_a_pick_loads() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.skip_startup_splash();
    runner
        .menu
        .open_labels(&["System", "Maintenance", "Saved Copies"]);
    runner
        .send(list_result(&[("bak-200", "Bak 12-14 09:30:00")]))
        .unwrap();
    runner.menu.select_label("Bak 12-14 09:30:00");
    press(&mut runner);
    runner
        .send(list_result(&[
            ("bak-300", "Bak 12-14 14:05:00"),
            ("bak-200", "Bak 12-14 09:30:00"),
        ]))
        .unwrap();

    runner.display.confirm_dialog.as_mut().unwrap().cursor = 1;
    assert_eq!(
        effects(&press(&mut runner)),
        vec![RuntimePlatformEffect::StoreLoadSavedCopy {
            name: "bak-200".into()
        }]
    );
}

#[test]
fn a_saved_copy_that_is_gone_toasts_and_refreshes_the_list() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.skip_startup_splash();
    let messages = runner
        .send(HostMessage::RuntimeResult {
            result: RuntimeStoreResult::LoadSavedCopyResult {
                name: "bak-9".into(),
                payload: None,
            },
        })
        .unwrap();
    assert_eq!(
        runner
            .display
            .toast
            .as_ref()
            .map(|toast| toast.message.as_str()),
        Some("That copy is gone")
    );
    assert_eq!(
        effects(&messages),
        vec![RuntimePlatformEffect::StoreListSavedCopies]
    );
}
