use super::*;

#[test]
pub(crate) fn turning_instrument_and_bus_auto_name_on_replaces_manual_names() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.instruments[0].kind = InstrumentType::Sampler;
    runner.instruments[0].name = "manual inst".into();
    runner.instruments[0].auto_name = false;
    runner.fx_buses[0].slots[0].fx_type = "delay".into();
    runner.fx_buses[0].slots[1].fx_type = "duck".into();
    runner.fx_buses[0].name = "manual bus".into();
    runner.fx_buses[0].auto_name = false;
    runner.rebuild_menu();

    runner.edit_menu_key("instruments.0.autoName", 1).unwrap();
    runner.edit_menu_key("mixer.buses.0.autoName", 1).unwrap();

    assert!(runner.instruments[0].auto_name);
    assert_eq!(runner.instruments[0].name, "Sampler");
    assert!(runner.fx_buses[0].auto_name);
    assert_eq!(runner.fx_buses[0].name, "Delay+Duck");
}

#[test]
pub(crate) fn build_layer_rows_put_auto_label_and_name_after_the_behavior_rows() {
    for (behavior_id, tail) in [
        (
            "life",
            &[
                "Seeded",
                "Auto Label",
                "Name",
                "Restart Layer",
                "Load Defaults",
            ][..],
        ),
        (
            "brain",
            &[
                "Seeded",
                "Auto Label",
                "Name",
                "Restart Layer",
                "Load Defaults",
            ][..],
        ),
        ("none", &["Auto Label", "Name"][..]),
    ] {
        let mut runner = NativeRunner::new(NativeRunnerConfig {
            behavior_id: behavior_id.into(),
            ..NativeRunnerConfig::default()
        })
        .unwrap();

        let _ = device_input(
            &mut runner,
            json!({ "type": "encoder_press", "id": "main" }),
        );
        let _ = device_input(
            &mut runner,
            json!({ "type": "encoder_press", "id": "main" }),
        );

        let labels = runner
            .menu
            .current_siblings()
            .iter()
            .map(|item| item.label.as_str())
            .collect::<Vec<_>>();
        assert!(labels[0].starts_with("Beh."), "{behavior_id}: {labels:?}");
        assert!(labels.ends_with(tail), "{behavior_id}: {labels:?}");
    }
}

#[test]
pub(crate) fn behavior_change_updates_active_layer_auto_name_label() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();

    let _ = device_input(
        &mut runner,
        json!({ "type": "encoder_press", "id": "main" }),
    );
    let _ = device_input(
        &mut runner,
        json!({ "type": "encoder_press", "id": "main" }),
    );
    select_behavior(&mut runner, "keys");

    assert_eq!(runner.layers[0].behavior_id, "keys");
    runner.menu.back();
    runner.rebuild_menu();
    let snapshot = runner.snapshot().unwrap();
    let lines = snapshot["display"]["lines"].as_array().unwrap();
    assert!(lines
        .iter()
        .any(|line| line.as_str().unwrap_or("") == "  L1: keys >"));
}

#[test]
fn a_play_page_jump_during_a_name_edit_keeps_the_name_without_its_trailing_space() {
    for flushed_before_jump in [false, true] {
        let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
        runner.instruments[0].name = "synth".into();
        runner.instruments[0].auto_name = false;
        runner.rebuild_menu();
        assert!(runner.menu.focus_item_key("instruments.0.name"));
        for input in [
            json!({ "type": "encoder_press", "id": "main" }),
            json!({ "type": "encoder_turn", "id": "main", "delta": 1 }),
            json!({ "type": "encoder_turn", "id": "main", "delta": -1 }),
        ] {
            device_input(&mut runner, input);
        }
        if flushed_before_jump {
            runner.make_deferred_work_due_now();
            runner.flush_deferred_menu_apply().unwrap();
        }
        device_input(&mut runner, json!({ "type": "button_fn", "pressed": true }));
        grid_tap(&mut runner, GRID_WIDTH - 1, 0);
        device_input(
            &mut runner,
            json!({ "type": "button_fn", "pressed": false }),
        );
        runner.make_deferred_work_due_now();
        runner.flush_deferred_menu_apply().unwrap();

        assert!(!runner.menu.state.editing);
        assert_eq!(
            runner.menu.value_for_key("instruments.0.name").as_deref(),
            Some("synth")
        );
        assert_eq!(
            runner.instruments[0].name, "synth",
            "flushed before jump: {flushed_before_jump}"
        );
    }
}

#[test]
fn an_encoder_name_edit_takes_a_space_and_trims_it_only_on_commit() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.instruments[0].name = "synth".into();
    runner.instruments[0].auto_name = false;
    runner.rebuild_menu();
    assert!(runner.menu.focus_item_key("instruments.0.name"));
    let press = || json!({ "type": "encoder_press", "id": "main" });
    let turn = |delta: i32| json!({ "type": "encoder_turn", "id": "main", "delta": delta });

    for input in [press(), turn(1), turn(-1), press()] {
        device_input(&mut runner, input);
    }
    assert!(runner.menu.state.editing);
    for input in [turn(1), press(), press()] {
        device_input(&mut runner, input);
    }
    assert!(!runner.menu.state.editing);
    assert_eq!(runner.instruments[0].name, "synth A");

    for input in [press(), turn(1), turn(-1), press(), press()] {
        device_input(&mut runner, input);
    }
    assert!(!runner.menu.state.editing);
    assert_eq!(
        runner.menu.value_for_key("instruments.0.name").as_deref(),
        Some("synth A")
    );
    assert_eq!(runner.instruments[0].name, "synth A");
}
