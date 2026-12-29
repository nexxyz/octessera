//! Rows that change under a row open for editing: the edit goes on where its row still is, and
//! has ended where the row is gone.

use super::audio_restart_persistence::{back, enter_edit, press, turn};
use super::in_place_menu_rows::runner_with_instrument;
use super::*;
use crate::native_menu::{NativeMenuItem, NativeMenuValue};
use crate::CoreRunner;

fn click_aux(runner: &mut NativeRunner) {
    device_input(runner, json!({ "type": "encoder_press", "id": "aux1" }));
}

/// An instrument of `kind` on I1, and Aux 1 bound to the action row `key` by Fn and its click.
fn runner_with_aux_action(kind: &str, key: &str) -> NativeRunner {
    let mut runner = runner_with_instrument(kind);
    assert!(runner.menu.focus_item_key(key), "{key}");
    device_input(&mut runner, json!({ "type": "button_fn", "pressed": true }));
    click_aux(&mut runner);
    device_input(
        &mut runner,
        json!({ "type": "button_fn", "pressed": false }),
    );
    runner
}

fn click_aux_and_confirm(runner: &mut NativeRunner) {
    click_aux(runner);
    assert!(runner.display.confirm_dialog.is_some());
    turn(runner, 1);
    press(runner);
}

/// The keys of the rows an edit can open in `item`.
fn editable_keys(item: &NativeMenuItem, keys: &mut Vec<String>) {
    let edits = item.children.is_empty()
        && !matches!(
            item.value,
            NativeMenuValue::Group | NativeMenuValue::Action(_)
        );
    keys.extend(item.key.clone().filter(|_| edits));
    for child in &item.children {
        editable_keys(child, keys);
    }
}

fn send_result(runner: &mut NativeRunner, result: RuntimeStoreResult) {
    runner.send(HostMessage::RuntimeResult { result }).unwrap();
}

#[test]
fn a_reset_from_an_aux_click_ends_the_edit_of_a_row_it_takes_away() {
    for kind in ["synth", "midi_drum"] {
        let mut keys = Vec::new();
        editable_keys(&runner_with_instrument(kind).menu.root, &mut keys);
        keys.retain(|key| key.starts_with("instruments.0."));
        let mut ended = 0;
        for key in keys {
            let mut runner = runner_with_aux_action(kind, "instruments.0.reset");
            enter_edit(&mut runner, &key);
            assert!(runner.menu.state.editing, "{key}");
            let edited = runner.menu.current_key().unwrap().to_owned();

            click_aux_and_confirm(&mut runner);

            assert_eq!(runner.instruments[0].kind, InstrumentType::None);
            let stays = runner.menu.item_for_key(&edited).is_some();
            assert_eq!(runner.menu.state.editing, stays, "{edited}");
            if stays {
                assert_eq!(runner.menu.current_key(), Some(edited.as_str()));
            }
            ended += usize::from(!stays);
            back(&mut runner);
            press(&mut runner);
        }
        assert!(ended > 5, "{kind}: {ended}");
    }
}

#[test]
fn a_clone_from_an_aux_click_leaves_the_edit_on_its_row() {
    let mut runner = runner_with_aux_action("synth", "instruments.0.clone");
    runner.instruments[5].kind = InstrumentType::None;
    runner.rebuild_menu();
    enter_edit(&mut runner, "instruments.5.name");

    click_aux_and_confirm(&mut runner);

    assert_eq!(runner.instruments[5].kind, InstrumentType::Synth);
    assert_eq!(runner.menu.current_key(), Some("instruments.5.name"));
    assert!(runner.menu.state.editing);
}

#[test]
fn a_rename_result_ends_the_edit_of_the_new_name_it_takes_away() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    send_result(
        &mut runner,
        RuntimeStoreResult::ListPresetsResult {
            names: vec!["A".into(), "B".into()],
        },
    );
    assert!(runner.menu.focus_item_key("preset.renamePick.A"));
    press(&mut runner);
    assert!(runner.menu.focus_item_key("preset.rename.apply"));
    turn(&mut runner, -1);
    press(&mut runner);
    assert_eq!(runner.menu.current_key(), Some("system.draftName"));
    assert!(runner.menu.state.editing);

    send_result(
        &mut runner,
        RuntimeStoreResult::RenamePresetResult {
            from: "A".into(),
            name: "C".into(),
        },
    );

    assert_eq!(runner.menu.current_key(), Some("preset.renamePick.C"));
    assert!(!runner.menu.state.editing);
}

#[test]
fn a_loaded_system_keeps_an_edit_on_its_row_and_ends_one_whose_row_is_gone() {
    for (key, stays) in [("auxAutoHints", true), ("auxPriority", false)] {
        let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
        let config = config_with(
            &runner,
            json!({ "runtimeConfig": { "auxAutoMapEnabled": false } }),
        );
        let system = split_system_patch_documents(&config).unwrap().system;
        let request = crate::RuntimePlatformRequest::new(
            RuntimePlatformEffect::StoreLoadSystem,
            "load-system".into(),
            None,
        );
        runner.register_platform_request(&request);
        enter_edit(&mut runner, key);
        assert!(runner.menu.state.editing);

        send_result(
            &mut runner,
            RuntimeStoreResult::LoadSystemResult {
                payload: Some(system),
            }
            .with_identity(request.request_id, request.revision),
        );

        assert_eq!(runner.menu.item_for_key(key).is_some(), stays, "{key}");
        assert_eq!(runner.menu.state.editing, stays, "{key}");
        assert_eq!(runner.menu.current_key() == Some(key), stays, "{key}");
    }
}
