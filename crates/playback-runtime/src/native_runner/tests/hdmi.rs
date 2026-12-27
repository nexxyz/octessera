use super::device_config_apply::{board_runner, commit_setting};
use super::*;
use crate::native_menu::NativeMenuValue;

pub(super) fn hdmi_runner() -> NativeRunner {
    NativeRunner::new(NativeRunnerConfig {
        jack_audio_required: true,
        ..NativeRunnerConfig::default()
    })
    .unwrap()
}

#[test]
fn every_saved_hdmi_mode_loads_and_saves_back_unchanged() {
    let mut runner = hdmi_runner();
    for mode in [
        "terminal",
        "live-grid",
        "plain-grid",
        "active-behavior",
        "cycle-behaviors",
    ] {
        runner
            .apply_config_payload(config_with(
                &runner,
                json!({ "runtimeConfig": { "hdmi": { "mode": mode } } }),
            ))
            .unwrap();
        assert_eq!(
            runner.config_payload()["runtimeConfig"]["hdmi"]["mode"],
            mode
        );
        assert_eq!(
            super::super::system_persistence::SystemPersistenceState::system_document(&runner)
                .unwrap()["runtimeConfig"]["hdmi"]["mode"],
            mode
        );
    }
    assert_eq!(crate::NativeHdmiMode::from_wire_name("Terminal"), None);
}

#[test]
fn hdmi_menu_displays_terminal_for_the_stored_terminal_mode() {
    let mut runner = hdmi_runner();
    let item = runner.menu.item_for_key("hdmi.mode").unwrap();
    assert_eq!(
        item.value,
        NativeMenuValue::Enum {
            options: vec![
                "terminal".into(),
                "live-grid".into(),
                "plain-grid".into(),
                "active-behavior".into(),
                "cycle-behaviors".into(),
            ],
            selected: 0,
        }
    );
    assert_eq!(
        runner.menu.value_for_key("hdmi.mode").as_deref(),
        Some("terminal")
    );
    assert!(runner.menu.focus_item_key("hdmi.mode"));
    assert!(runner
        .menu
        .snapshot()
        .lines
        .iter()
        .any(|line| line.contains("Terminal")));

    assert_eq!(
        runner.config_payload()["runtimeConfig"]["hdmi"]["mode"],
        "terminal"
    );
    assert_eq!(
        snapshot_from(&runner.messages_with_snapshot().unwrap())["hdmi"]["mode"],
        "terminal"
    );
}

#[test]
fn hdmi_snapshot_defaults_to_terminal_black_grid() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    let snapshot = snapshot_from(&runner.messages_with_snapshot().unwrap());

    assert_eq!(snapshot["hdmi"]["mode"], "terminal");
    assert_eq!(snapshot["hdmi"]["showGridlines"], false);
    assert_eq!(snapshot["hdmi"]["cycleMeasures"], 4);
    assert_eq!(
        snapshot["hdmi"]["grid"]["rgb"].as_array().unwrap().len(),
        192
    );
    assert!(snapshot["hdmi"]["grid"]["rgb"]
        .as_array()
        .unwrap()
        .iter()
        .all(|v| v == 0));
    assert!(snapshot["hdmi"]["grid"]["active"]
        .as_array()
        .unwrap()
        .iter()
        .all(|v| v == false));
}

#[test]
fn hdmi_config_payload_clamps_and_persists_menu_values() {
    let mut runner = hdmi_runner();
    assert!(runner.menu.focus_item_key("hdmi.mode"));
    assert!(runner.menu.turn_key("hdmi.mode", 4));
    assert!(runner.apply_menu_key_fast("hdmi.mode"));
    assert!(runner.menu.focus_item_key("hdmi.showGridlines"));
    assert!(runner.menu.turn_key("hdmi.showGridlines", 1));
    assert!(runner.apply_menu_key_fast("hdmi.showGridlines"));
    assert!(runner.menu.focus_item_key("hdmi.cycleMeasures"));
    assert!(runner.menu.turn_key("hdmi.cycleMeasures", 100));
    assert!(runner.apply_menu_key_fast("hdmi.cycleMeasures"));

    let payload = runner.config_payload();
    assert_eq!(payload["runtimeConfig"]["hdmi"]["mode"], "cycle-behaviors");
    assert_eq!(payload["runtimeConfig"]["hdmi"]["showGridlines"], true);
    assert_eq!(payload["runtimeConfig"]["hdmi"]["cycleMeasures"], 64);
}

#[test]
fn hdmi_menu_can_return_to_none() {
    let mut runner = hdmi_runner();

    assert!(runner.menu.focus_item_key("hdmi.mode"));
    assert!(runner.menu.turn_key("hdmi.mode", 1));
    assert!(runner.apply_menu_key_fast("hdmi.mode"));
    assert_eq!(
        runner.config_payload()["runtimeConfig"]["hdmi"]["mode"],
        "live-grid"
    );

    assert!(runner.menu.turn_key("hdmi.mode", -1));
    assert_eq!(
        runner.menu.value_for_key("hdmi.mode").as_deref(),
        Some("terminal")
    );
    assert!(runner.apply_menu_key_fast("hdmi.mode"));
    assert_eq!(
        runner.config_payload()["runtimeConfig"]["hdmi"]["mode"],
        "terminal"
    );
}

#[test]
fn hdmi_full_menu_apply_normalizes_terminal() {
    let mut runner = hdmi_runner();
    assert!(runner.menu.focus_item_key("hdmi.mode"));
    assert!(runner.menu.turn_key("hdmi.mode", 1));
    assert!(runner.apply_menu_key_fast("hdmi.mode"));
    assert!(runner.menu.turn_key("hdmi.mode", -1));

    runner.apply_current_menu_edit().unwrap();

    assert_eq!(
        runner.config_payload()["runtimeConfig"]["hdmi"]["mode"],
        "terminal"
    );
}

#[test]
fn hdmi_terminal_payload_displays_terminal() {
    let mut runner = hdmi_runner();
    runner
        .apply_config_payload(config_with(
            &runner,
            json!({
                "runtimeConfig": { "hdmi": { "mode": "live-grid" } }
            }),
        ))
        .unwrap();
    runner
        .apply_config_payload(config_with(
            &runner,
            json!({
                "runtimeConfig": {
                    "hdmi": { "mode": "terminal", "showGridlines": true }
                }
            }),
        ))
        .unwrap();

    assert_eq!(
        runner.menu.value_for_key("hdmi.mode").as_deref(),
        Some("terminal")
    );
    assert_eq!(
        runner.config_payload()["runtimeConfig"]["hdmi"]["mode"],
        "terminal"
    );
    assert_eq!(
        snapshot_from(&runner.messages_with_snapshot().unwrap())["hdmi"]["mode"],
        "terminal"
    );
}

#[test]
fn hdmi_bars_per_cycle_is_only_present_in_cycle_behaviors() {
    for (delta, mode) in [
        (0, "terminal"),
        (1, "live-grid"),
        (2, "plain-grid"),
        (3, "active-behavior"),
        (4, "cycle-behaviors"),
    ] {
        let mut runner = hdmi_runner();
        assert!(runner.menu.focus_item_key("hdmi.mode"));
        if delta != 0 {
            assert!(runner.menu.turn_key("hdmi.mode", delta));
            assert!(runner.apply_menu_key_fast("hdmi.mode"));
        }

        let cycle_item = runner.menu.item_for_key("hdmi.cycleMeasures");
        if mode == "cycle-behaviors" {
            let item = cycle_item.expect("Bars per Cycle row");
            assert_eq!(item.label, "Bars per Cycle");
            assert_eq!(
                item.value,
                NativeMenuValue::Number {
                    value: 4,
                    min: 1,
                    max: 64,
                    step: 1,
                    curve: Default::default(),
                }
            );
        } else {
            assert!(
                cycle_item.is_none(),
                "unexpected Bars per Cycle row in {mode}"
            );
        }
        assert_eq!(
            runner
                .menu
                .item_for_key("hdmi.showGridlines")
                .unwrap()
                .label,
            "Grid Lines"
        );
        assert_eq!(
            runner.config_payload()["runtimeConfig"]["hdmi"]["mode"],
            mode
        );
    }
}

#[test]
fn hdmi_payload_rejects_cycle_measures_past_the_limit() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    let cycle = |measures: u32| json!({ "runtimeConfig": { "hdmi": { "mode": "cycle-behaviors", "cycleMeasures": measures } } });
    runner
        .apply_config_payload(config_with(&runner, cycle(64)))
        .unwrap();
    assert_eq!(
        runner.config_payload()["runtimeConfig"]["hdmi"]["cycleMeasures"],
        64
    );
    let payload = config_with(&runner, cycle(1_000));
    assert_rejected_without_byte_changes(&mut runner, payload);
}

#[test]
fn hdmi_active_behavior_source_follows_loaded_active_layer() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();

    runner
        .apply_config_payload(config_with(
            &runner,
            json!({
                "runtimeConfig": {
                    "activeLayerIndex": 2,
                    "hdmi": { "mode": "active-behavior" }
                }
            }),
        ))
        .unwrap();

    let snapshot = snapshot_from(&runner.messages_with_snapshot().unwrap());
    assert_eq!(snapshot["hdmi"]["mode"], "active-behavior");
    assert_eq!(snapshot["hdmi"]["sourceLayerIndex"], 2);
}

#[test]
fn hdmi_mode_changes_its_rows_in_place_to_match_a_full_rebuild() {
    let mut runner = board_runner(true);
    let rebuilds = runner.menu.rebuild_count;

    for (delta, mode) in [
        (1, "live-grid"),
        (3, "cycle-behaviors"),
        (-3, "live-grid"),
        (-1, "terminal"),
        (4, "cycle-behaviors"),
        (-4, "terminal"),
    ] {
        let _ = commit_setting(&mut runner, "hdmi.mode", delta);
        assert_eq!(runner.display.hdmi.mode.wire_name(), mode);
        assert_eq!(runner.menu.rebuild_count, rebuilds);
        assert_eq!(
            runner.menu.root,
            crate::native_menu::NativeMenuModel::new(runner.menu_config()).root
        );
        assert_eq!(
            runner.menu.current_group_path(),
            "Menu > System > Display > HDMI Video"
        );
        assert_eq!(runner.menu.state.cursor, 0);
        assert!(!runner.menu.state.editing);
    }
}
