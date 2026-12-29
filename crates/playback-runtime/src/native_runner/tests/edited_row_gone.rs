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

fn turn_aux(runner: &mut NativeRunner, delta: i32) {
    device_input(
        runner,
        json!({ "type": "encoder_turn", "id": "aux1", "delta": delta }),
    );
}

/// An instrument of `kind` on I1, and Aux 1 bound to the row `key` by Fn and its click.
fn runner_with_aux_on(kind: &str, key: &str) -> NativeRunner {
    let mut runner = runner_with_instrument(kind);
    bind_aux(&mut runner, key);
    runner
}

fn bind_aux(runner: &mut NativeRunner, key: &str) {
    assert!(runner.menu.focus_item_key(key), "{key}");
    held(runner, "button_fn", click_aux);
}

fn click_aux_and_confirm(runner: &mut NativeRunner) {
    click_aux(runner);
    confirm(runner);
}

fn confirm(runner: &mut NativeRunner) {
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

fn load_system_without_auto_map(runner: &mut NativeRunner) {
    let config = config_with(
        runner,
        json!({ "runtimeConfig": { "auxAutoMapEnabled": false } }),
    );
    let system = split_system_patch_documents(&config).unwrap().system;
    let request = crate::RuntimePlatformRequest::new(
        RuntimePlatformEffect::StoreLoadSystem,
        "load-system".into(),
        None,
    );
    runner.register_platform_request(&request);
    send_result(
        runner,
        RuntimeStoreResult::LoadSystemResult {
            payload: Some(system),
        }
        .with_identity(request.request_id, request.revision),
    );
}

/// The text of the open row and where its text cursor stands.
fn open_text(runner: &NativeRunner) -> (String, usize) {
    assert!(runner.menu.state.editing);
    match &runner.menu.current_siblings()[runner.menu.state.cursor].value {
        NativeMenuValue::Text { value, cursor, .. } => (value.clone(), *cursor),
        other => panic!("not a text row: {other:?}"),
    }
}

#[test]
fn a_reset_from_an_aux_click_ends_the_edit_of_a_row_it_takes_away() {
    for kind in ["synth", "midi_drum"] {
        let mut keys = Vec::new();
        editable_keys(&runner_with_instrument(kind).menu.root, &mut keys);
        keys.retain(|key| key.starts_with("instruments.0."));
        let mut ended = 0;
        for key in keys {
            let mut runner = runner_with_aux_on(kind, "instruments.0.reset");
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
    let mut runner = runner_with_aux_on("synth", "instruments.0.clone");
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
        enter_edit(&mut runner, key);
        assert!(runner.menu.state.editing);

        load_system_without_auto_map(&mut runner);

        assert_eq!(runner.menu.item_for_key(key).is_some(), stays, "{key}");
        assert_eq!(runner.menu.state.editing, stays, "{key}");
        assert_eq!(runner.menu.current_key() == Some(key), stays, "{key}");
    }
}

#[test]
fn a_preset_result_leaves_an_open_name_as_typed() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    enter_edit(&mut runner, "system.draftName");
    turn(&mut runner, 1);
    back(&mut runner);
    let saved = crate::clean_preset_name(&runner.menu.value_for_key("system.draftName").unwrap());
    assert!(runner.menu.focus_item_key("preset.saveAs.save"));
    press(&mut runner);
    confirm(&mut runner);
    enter_edit(&mut runner, "system.draftName");
    turn(&mut runner, 1);
    let typed = open_text(&runner);
    assert_ne!(typed.0, saved);

    send_result(
        &mut runner,
        RuntimeStoreResult::SavePresetResult {
            name: saved.clone(),
            outcome: "saved".into(),
        },
    );

    assert_eq!(
        runner.patch_store.current_preset_name.as_deref(),
        Some(saved.as_str())
    );
    assert_eq!(open_text(&runner), typed);
    back(&mut runner);
    assert_eq!(runner.patch_store.preset_draft_name, typed.0);
}

#[test]
fn a_preset_list_leaves_an_open_new_name_as_typed() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    let names = |names: &[&str]| RuntimeStoreResult::ListPresetsResult {
        names: names.iter().map(|name| (*name).into()).collect(),
    };
    send_result(&mut runner, names(&["B"]));
    assert!(runner.menu.focus_item_key("preset.renamePick.B"));
    press(&mut runner);
    assert!(runner.menu.focus_item_key("preset.rename.apply"));
    turn(&mut runner, -1);
    press(&mut runner);
    turn(&mut runner, 1);
    let typed = open_text(&runner);

    send_result(&mut runner, names(&["A", "B"]));

    assert_eq!(open_text(&runner), typed);
}

#[test]
fn a_loaded_system_leaves_every_open_name_as_typed() {
    for key in [
        "instruments.0.name",
        "layers.0.name",
        "mixer.buses.0.name",
        "system.draftName",
    ] {
        let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
        enter_edit(&mut runner, key);
        turn(&mut runner, 1);
        let typed = open_text(&runner);

        load_system_without_auto_map(&mut runner);

        assert!(!runner.aux_auto_map_enabled);
        assert_eq!(runner.menu.current_key(), Some(key));
        assert_eq!(open_text(&runner), typed, "{key}");
    }
}

#[test]
fn an_aux_turn_of_an_auto_label_leaves_the_open_edit_alone() {
    type AutoLabel = fn(&NativeRunner) -> bool;
    let labels: [(&str, AutoLabel); 2] = [
        ("layers.0.autoName", |runner| runner.layers[0].auto_name),
        ("mixer.buses.0.autoName", |runner| {
            runner.fx_buses[0].auto_name
        }),
    ];
    for (key, auto_label) in labels {
        let mut runner = runner_with_aux_on("synth", key);
        for edited in ["mixer.buses.0.pan", "instruments.0.synth.osc1.levelPct"] {
            enter_edit(&mut runner, edited);
            for (delta, on) in [(-1, false), (1, true)] {
                turn_aux(&mut runner, delta);
                assert_eq!(auto_label(&runner), on, "{key}");
                assert_eq!(runner.menu.current_key(), Some(edited), "{key}");
                assert!(runner.menu.state.editing, "{key}");
            }
            back(&mut runner);
        }
    }
}

#[test]
fn a_reset_from_an_aux_click_outside_the_instrument_closes_a_lost_group_in_place() {
    let entry = "aux:1:turn.instruments.0.synth.osc1.levelPct";
    let mut runner = runner_with_aux_on("synth", "instruments.0.reset");
    assert!(runner.menu.focus_item_key(entry));
    let turn = "Menu > Link > Mappings > Aux Mappings > Aux 2 > Turn: (none)";
    let page = format!("{turn} > Shape > Instrument * > Synth > Osc 1");
    assert_eq!(runner.menu.current_group_path(), page);

    click_aux_and_confirm(&mut runner);

    let closed = format!("{turn} > Shape > Instrument 1");
    assert_eq!(runner.menu.current_group_path(), closed);
}

#[test]
fn a_reset_from_an_aux_click_inside_the_instrument_lands_on_its_type() {
    let mut runner = runner_with_aux_on("synth", "instruments.0.reset");
    assert!(runner
        .menu
        .focus_item_key("instruments.0.synth.osc1.levelPct"));

    click_aux_and_confirm(&mut runner);

    assert_eq!(runner.menu.current_key(), Some("instruments.0.type"));
}

#[test]
fn system_rows_that_come_and_go_leave_the_cursor_and_the_edit_on_their_row() {
    type Show = fn(&mut crate::native_menu::NativeMenuModel, bool);
    let rows: [(&str, Show); 4] = [
        ("audioOutputs.hdmi", |menu, shown| {
            menu.show_usb_to_rows(!shown, false, false, &[], &[]);
        }),
        ("usb.sdTransferStop", |menu, shown| {
            menu.show_usb_to_rows(!shown, false, false, &[], &[]);
        }),
        ("hdmi.showGridlines", |menu, shown| {
            menu.show_hdmi_cycle_row(shown.then_some(4));
        }),
        ("auxAutoHints", |menu, shown| {
            menu.show_aux_priority_row(shown.then_some(AuxPriority::Auto));
        }),
    ];
    for (key, show) in rows {
        let mut runner = super::device_config_apply::board_runner(true);
        show(&mut runner.menu, true);
        assert!(runner.menu.focus_item_key(key), "{key}");
        runner.menu.state.editing = true;
        for shown in [false, true, false] {
            show(&mut runner.menu, shown);
            assert_eq!(runner.menu.current_key(), Some(key));
            assert!(runner.menu.state.editing, "{key}");
        }
    }
}

/// Opens the name `key` and types one letter at its end.
fn type_a_letter(runner: &mut NativeRunner, key: &str) -> (String, usize) {
    enter_edit(runner, key);
    turn(runner, 1);
    open_text(runner)
}

#[test]
fn an_aux_turn_leaves_a_name_open_for_editing_as_typed() {
    for (name, turned) in [
        ("instruments.0.name", "instruments.0.mixer.route"),
        ("instruments.0.name", "instruments.0.noteBehavior"),
        ("instruments.0.name", "instruments.0.vibrato.rateMode"),
        ("instruments.0.name", "instruments.0.type"),
        ("mixer.buses.0.name", "mixer.buses.0.slot1.type"),
        ("mixer.buses.0.name", "mixer.buses.0.autoName"),
    ] {
        for delta in [1, -1] {
            if delta == 1 && turned.ends_with("autoName") {
                continue;
            }
            let mut runner = runner_with_instrument("synth");
            runner.instruments[0].vibrato.enabled = true;
            runner.rebuild_menu();
            bind_aux(&mut runner, turned);
            turn_aux(&mut runner, -delta);
            let typed = type_a_letter(&mut runner, name);

            turn_aux(&mut runner, delta);

            assert_eq!(runner.menu.current_key(), Some(name), "{turned}");
            assert_eq!(open_text(&runner), typed, "{turned}");
        }
    }
}

#[test]
fn a_letter_typed_after_an_aux_renames_the_instrument_follows_its_new_name() {
    let mut runner = runner_with_aux_on("sampler", "instruments.0.type");
    enter_edit(&mut runner, "instruments.0.name");
    let (name, at) = open_text(&runner);
    assert_eq!(at, name.len());

    while open_text(&runner).0.len() >= name.len() {
        turn_aux(&mut runner, 1);
    }
    let (renamed, at) = open_text(&runner);
    assert_eq!(at, renamed.len());
    turn(&mut runner, 1);

    assert_eq!(open_text(&runner).0, format!("{renamed}A"));
}

#[test]
fn a_layer_switch_leaves_a_layer_name_open_for_editing_as_typed() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    let typed = type_a_letter(&mut runner, "layers.0.name");

    held(&mut runner, "button_fn", |runner| grid_tap(runner, 0, 1));

    assert_eq!(runner.active_layer_index, 1);
    assert_eq!(runner.menu.current_key(), Some("layers.0.name"));
    assert_eq!(open_text(&runner), typed);
}
