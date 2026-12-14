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

fn list_result(names: &[&str]) -> HostMessage {
    HostMessage::RuntimeResult {
        result: RuntimeStoreResult::ListSavedCopiesResult {
            names: names.iter().map(|name| name.to_string()).collect(),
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
        .send(list_result(&["Recovery Copy", "Backup 1", "Backup 2"]))
        .unwrap();
    assert!(runner.menu.focus_item_key("savedCopy.load.Backup 1"));
    assert!(runner.menu.focus_item_key("savedCopy.load.Recovery Copy"));
    runner.menu.select_label("Backup 2");
    let confirmation = press(&mut runner);
    assert_eq!(
        snapshot_from(&confirmation)["display"]["title"],
        "Confirm Load"
    );
    assert!(effects(&confirmation).is_empty());

    runner.display.confirm_dialog.as_mut().unwrap().cursor = 1;
    assert_eq!(
        effects(&press(&mut runner)),
        vec![RuntimePlatformEffect::StoreLoadSavedCopy {
            name: "Backup 2".into()
        }]
    );

    runner
        .send(HostMessage::RuntimeResult {
            result: RuntimeStoreResult::LoadSavedCopyResult {
                name: "Backup 2".into(),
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
        Some("Restored Backup 2")
    );
}

#[test]
fn a_saved_copy_that_is_gone_says_not_found() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.skip_startup_splash();
    runner
        .send(HostMessage::RuntimeResult {
            result: RuntimeStoreResult::LoadSavedCopyResult {
                name: "Backup 9".into(),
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
        Some("Not found: Backup 9")
    );
}
