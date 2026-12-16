use super::*;
use crate::native_menu::PlatformAction;
use crate::protocol::SampleEntry;

fn press_main(runner: &mut NativeRunner) -> Value {
    snapshot_from(
        &runner
            .send(HostMessage::DeviceInput {
                input: json!({ "type": "encoder_press", "id": "main" }),
                request_snapshot: Some(true),
            })
            .unwrap(),
    )
}

fn turn_main(runner: &mut NativeRunner, delta: i8) -> Value {
    snapshot_from(
        &runner
            .send(HostMessage::DeviceInput {
                input: json!({ "type": "encoder_turn", "id": "main", "delta": delta }),
                request_snapshot: Some(true),
            })
            .unwrap(),
    )
}

fn active_labels(snapshot: &Value) -> Vec<String> {
    snapshot["display"]["rows"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|row| row["active"] == true)
        .map(|row| row["label"].as_str().unwrap().to_string())
        .collect()
}

fn selected_row(snapshot: &Value) -> Value {
    let row = snapshot["selectedRow"].as_u64().unwrap() as usize;
    snapshot["display"]["rows"][row].clone()
}

#[test]
pub(crate) fn the_behavior_row_is_a_picker_that_opens_on_the_active_behavior() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    assert!(runner.menu.focus_item_key("behaviorId"));
    let snapshot = turn_main(&mut runner, 0);
    let row = selected_row(&snapshot);
    assert_eq!(row["kind"], "picker");
    assert_eq!(row["label"], "Beh.");
    assert_eq!(snapshot["display"]["bodyLayout"], "rows");

    let snapshot = press_main(&mut runner);
    assert_eq!(snapshot["display"]["bodyLayout"], "list");
    assert_eq!(runner.menu.current_label(), Some("[Cellular]"));
    assert_eq!(active_labels(&snapshot), ["[Cellular]"]);
    let snapshot = press_main(&mut runner);
    assert_eq!(runner.menu.current_label(), Some("life"));
    assert_eq!(active_labels(&snapshot), ["life"]);

    turn_main(&mut runner, 1);
    assert_eq!(runner.menu.current_label(), Some("predator prey"));
    let snapshot = press_main(&mut runner);
    let row = selected_row(&snapshot);
    assert_eq!(
        (row["label"].as_str(), row["value"].as_str()),
        (Some("Beh."), Some("predator prey"))
    );
    press_main(&mut runner);
    assert_eq!(runner.menu.current_label(), Some("[Cellular]"));
    let snapshot = press_main(&mut runner);
    assert_eq!(runner.menu.current_label(), Some("predator prey"));
    assert_eq!(active_labels(&snapshot), ["predator prey"]);
}

#[test]
pub(crate) fn a_parameter_picker_points_at_its_binding_and_opens_on_its_path() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    assert!(runner.menu.focus_item_key("aux:0:turn"));
    let snapshot = press_main(&mut runner);
    assert_eq!(runner.menu.current_label(), Some("(none)"));
    assert_eq!(active_labels(&snapshot), ["(none)"]);

    turn_main(&mut runner, 20);
    assert_eq!(runner.menu.current_label(), Some("Play"));
    press_main(&mut runner);
    press_main(&mut runner);
    let entry = runner.menu.current_label().unwrap().to_owned();
    press_main(&mut runner);
    assert_eq!(runner.menu.current_key(), Some("aux:0:turn"));
    assert_eq!(selected_row(&turn_main(&mut runner, 0))["kind"], "picker");

    let snapshot = press_main(&mut runner);
    assert_eq!(runner.menu.current_label(), Some("Play"));
    assert_eq!(active_labels(&snapshot), ["Play"]);
    assert!(snapshot["display"]["rows"]
        .as_array()
        .unwrap()
        .iter()
        .any(|row| row["label"]
            .as_str()
            .is_some_and(|label| label.starts_with("Current: "))
            && row["active"].is_null()));
    press_main(&mut runner);
    let snapshot = press_main(&mut runner);
    assert_eq!(runner.menu.current_label(), Some(entry.as_str()));
    assert_eq!(active_labels(&snapshot), [entry.as_str()]);
}

#[test]
pub(crate) fn the_loaded_sample_row_opens_the_browser_on_the_loaded_file() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.instruments[0].kind = InstrumentType::Sampler;
    runner.instruments[0].sample_paths[0] = Some("Drums/kick.wav".into());
    runner.rebuild_menu();
    assert!(runner
        .menu
        .focus_item_key("sample.loaded:0:0:Drums/kick.wav"));
    let row = selected_row(&turn_main(&mut runner, 0));
    assert_eq!(row["kind"], "picker");
    assert_eq!(
        (row["label"].as_str(), row["value"].as_str()),
        (Some("S1"), Some("kick.wav"))
    );

    press_main(&mut runner);
    assert_eq!(
        runner
            .sample_browser
            .as_ref()
            .map(|browser| browser.dir.as_str()),
        Some("Drums")
    );
    let _ = runner
        .send(HostMessage::RuntimeResult {
            result: RuntimeStoreResult::SampleListResult {
                instrument_slot: 0,
                sample_slot: 0,
                dir: "Drums".into(),
                entries: ["clap.wav", "hat.wav", "kick.wav"]
                    .iter()
                    .map(|name| SampleEntry {
                        name: (*name).into(),
                        path: format!("Drums/{name}"),
                        is_dir: false,
                    })
                    .collect(),
            },
        })
        .unwrap();
    let snapshot = turn_main(&mut runner, 0);
    assert_eq!(snapshot["display"]["bodyLayout"], "list");
    assert_eq!(runner.menu.current_label(), Some("kick.wav"));
    assert_eq!(active_labels(&snapshot), ["kick.wav"]);
}

#[test]
pub(crate) fn preset_load_lists_use_the_list_layout_without_a_pointer() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner
        .menu
        .open_labels(&["Shape", "I1: Synth direct", "Synth"]);
    runner.menu.select_label("Preset");
    let snapshot = press_main(&mut runner);
    assert_eq!(snapshot["display"]["bodyLayout"], "list");
    assert!(active_labels(&snapshot).is_empty());
}

fn row_kind(snapshot: &Value, label: &str) -> Value {
    snapshot["display"]["rows"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["label"] == label)
        .unwrap_or_else(|| panic!("no row {label}"))["kind"]
        .clone()
}

fn label_for_key(runner: &NativeRunner, key: &str) -> String {
    runner.menu.item_for_key(key).unwrap().label
}

/// The label of the Aux picker that holds the row with `key`.
fn aux_picker_label(runner: &NativeRunner, key: &str) -> Option<String> {
    let link = runner
        .menu
        .root
        .children
        .iter()
        .find(|item| item.label == "Link")?;
    let aux = link
        .children
        .iter()
        .find(|item| item.label == "Mappings")?
        .children
        .iter()
        .find(|item| item.label == "Aux Mappings")?;
    aux.children
        .iter()
        .flat_map(|bank| bank.children.iter())
        .find(|picker| {
            picker
                .children
                .iter()
                .any(|row| row.key.as_deref() == Some(key))
        })
        .map(|picker| picker.label.clone())
}

#[test]
pub(crate) fn picker_list_entries_pick_without_an_action_mark() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    assert!(runner.menu.focus_item_key("behaviorId"));
    press_main(&mut runner);
    let snapshot = press_main(&mut runner);
    assert_eq!(row_kind(&snapshot, ".."), "entry");
    assert_eq!(row_kind(&snapshot, "life"), "entry");

    runner.aux_bindings[0] = Some(NativeAuxBinding {
        turn_key: Some("layers.0.link.triggerProbabilityHighPct".into()),
        press_action: None,
    });
    runner.rebuild_menu();
    assert!(runner.menu.focus_item_key("aux:0:turn"));
    let snapshot = press_main(&mut runner);
    assert_eq!(row_kind(&snapshot, "(none)"), "entry");
    assert_eq!(row_kind(&snapshot, "Current: L1 High Prob"), "action");
}

#[test]
pub(crate) fn a_binding_restored_from_saved_config_shows_its_menu_label() {
    let mut saved = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    saved.aux_bindings[0] = Some(NativeAuxBinding {
        turn_key: Some("layers.0.link.triggerProbabilityHighPct".into()),
        press_action: None,
    });
    let payload = saved.config_payload();

    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.apply_config_payload(payload).unwrap();
    assert_eq!(label_for_key(&runner, "aux:0:turn"), "Turn: L1 High Prob");
    assert_eq!(
        label_for_key(&runner, "aux:0:turn.current"),
        "Current: L1 High Prob"
    );
}

#[test]
pub(crate) fn clk_pickers_show_the_bound_action_name() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.aux_bindings[0] = Some(NativeAuxBinding {
        turn_key: None,
        press_action: Some(NativeMenuAction::PlatformEffect(PlatformAction::PlayFxMap)),
    });
    runner.shift_aux_bindings[1] = Some(NativeAuxBinding {
        turn_key: None,
        press_action: Some(NativeMenuAction::PlatformEffect(
            PlatformAction::DefaultSave,
        )),
    });
    runner.rebuild_menu();
    assert_eq!(
        aux_picker_label(&runner, "aux1.click.current").as_deref(),
        Some("Click: Assign FX")
    );
    assert_eq!(
        aux_picker_label(&runner, "shift_aux2.click.current").as_deref(),
        Some("S+Click: Save Default")
    );
}

#[test]
pub(crate) fn picking_a_clk_action_names_it_on_the_aux_page() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.menu.open_labels(&[
        "Link",
        "Mappings",
        "Aux Mappings",
        "Aux 1",
        "Click: (none)",
        "Actions",
    ]);
    runner.menu.select_label("Assign FX");
    press_main(&mut runner);
    let _ = runner.snapshot().unwrap();
    assert_eq!(
        aux_picker_label(&runner, "aux1.click.current").as_deref(),
        Some("Click: Assign FX")
    );
}

#[test]
fn a_binding_shows_one_target_name_in_its_toast_its_cc_row_and_its_fader_row() {
    const BUS_MIX: &str = "mixer.buses.0.slot2.params.mixPct";
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner
        .apply_config_payload(crate::pi_default_config())
        .unwrap();
    let saved = number_binding(BUS_MIX, "Mix (saved long ago)", 0.0, 100.0, 1.0);
    runner.aux_bindings[0] = Some(NativeAuxBinding {
        turn_key: Some(BUS_MIX.into()),
        press_action: None,
    });
    runner.midi_cc_mappings[0].target = Some(saved.clone());
    runner.faders.sliders[0][0] = Some(saved);
    runner.rebuild_menu();

    let name = "B1 Rvb Mix";
    assert_eq!(
        label_for_key(&runner, "midiCc.0.target"),
        format!("Target: {name}")
    );
    assert_eq!(
        label_for_key(&runner, "play.faders.0.target"),
        format!("Target: {name}")
    );
    device_input(
        &mut runner,
        json!({ "type": "encoder_turn", "delta": 1, "id": "aux1" }),
    );
    let toast = runner.display.toast.as_ref().unwrap().message.clone();
    assert!(toast.starts_with(&format!("{name}: ")), "{toast}");
}
