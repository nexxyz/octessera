use super::*;

#[test]
pub(crate) fn fx_bus_slot_type_edits_into_config_payload() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.edit_menu_key("mixer.buses.0.slot3.type", 1).unwrap();

    assert_eq!(
        runner.config_payload()["runtimeConfig"]["mixer"]["buses"][0]["slot3"]["type"],
        "tremolo"
    );
    assert_eq!(
        runner.config_payload()["runtimeConfig"]["mixer"]["buses"][0]["slot3"]["tremolo"]["rateHz"],
        4.0
    );
}

#[test]
pub(crate) fn global_fx_slot_type_edits_into_config_payload() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner
        .edit_menu_key("mixer.master.slots.0.type", 1)
        .unwrap();

    assert_eq!(
        runner.config_payload()["runtimeConfig"]["mixer"]["master"]["slots"][0]["type"],
        "vinyl"
    );
    assert_eq!(
        runner.config_payload()["runtimeConfig"]["mixer"]["master"]["slots"][0]["vinyl"]
            ["cracklePct"],
        8
    );
}

#[test]
fn a_master_slot_can_select_and_edit_a_bitcrusher() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner
        .edit_menu_key("mixer.master.slots.0.type", 6)
        .unwrap();
    let slot = &runner.config_payload()["runtimeConfig"]["mixer"]["master"]["slots"][0];
    assert_eq!(slot["type"], "bitcrusher");
    assert_eq!(
        slot["bitcrusher"],
        json!({ "bits": 6, "rateDiv": 4, "mixPct": 100 })
    );

    runner.rebuild_menu();
    runner
        .edit_menu_key("mixer.master.slots.0.bitcrusher.bits", -2)
        .unwrap();
    assert_eq!(
        runner.config_payload()["runtimeConfig"]["mixer"]["master"]["slots"][0]["bitcrusher"]
            ["bits"],
        4
    );
}

#[test]
pub(crate) fn fx_params_edit_into_config_payload() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner
        .apply_config_payload(config_with(&runner, json!({
            "runtimeConfig": {
                "mixer": {
                    "buses": [{ "slot1": { "type": "delay", "delay": { "timeMs": 250, "feedback": 0.35, "mixPct": 35 } } }],
                    "master": { "slots": [{ "type": "distortion", "distortion": { "drive": 2.5, "clip": 0.6, "mixPct": 100 } }] }
                }
            }
        })))
        .unwrap();
    runner.rebuild_menu();

    runner
        .edit_menu_key("mixer.buses.0.slot1.delay.feedback", 1)
        .unwrap();
    runner
        .edit_menu_key("mixer.master.slots.0.distortion.clip", 1)
        .unwrap();

    let payload = runner.config_payload();
    assert_eq!(
        payload["runtimeConfig"]["mixer"]["buses"][0]["slot1"]["delay"]["feedback"],
        0.36
    );
    assert_eq!(
        payload["runtimeConfig"]["mixer"]["master"]["slots"][0]["distortion"]["clip"],
        0.65
    );
}

#[test]
pub(crate) fn invalid_bus_and_global_fx_types_are_rejected_on_load() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    let mut payload = runner.config_payload();
    payload["runtimeConfig"]["mixer"]["buses"][0]["slot1"] =
        json!({ "type": "pitch_shift", "pitch_shift": {} });
    payload["runtimeConfig"]["mixer"]["master"]["slots"][0] =
        json!({ "type": "delay", "delay": {} });

    assert_rejected_without_byte_changes(&mut runner, payload);
}

fn bind_aux2_to_bus_delay_mix(runner: &mut NativeRunner) -> &'static str {
    let key = "mixer.buses.0.slot1.delay.mixPct";
    runner.fx_buses[0].slots[0].fx_type = "delay".into();
    runner.fx_buses[0].slots[0].params =
        json!({ "timeMode": "ms", "timeMs": 250, "feedback": 0.35, "mixPct": 35 });
    runner.rebuild_menu();
    runner.aux_bindings[1] = Some(NativeAuxBinding {
        turn_key: Some(key.into()),
        press_action: None,
    });
    key
}

fn turn_aux2(runner: &mut NativeRunner) {
    device_input(
        runner,
        json!({ "type": "encoder_turn", "delta": -1, "id": "aux2" }),
    );
}

#[test]
pub(crate) fn aux_sweep_on_a_bus_fx_param_searches_the_menu_tree_only_once() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    let key = bind_aux2_to_bus_delay_mix(&mut runner);
    turn_aux2(&mut runner);
    let searches = runner.menu.key_paths.tree_searches();

    for _ in 0..10 {
        turn_aux2(&mut runner);
    }

    assert_eq!(runner.menu.key_paths.tree_searches(), searches);
    let mix = runner.menu.number_for_key(key).unwrap();
    assert!(mix < 35, "{mix}");
    assert_eq!(runner.fx_buses[0].slots[0].params["mixPct"], mix);
}

#[test]
pub(crate) fn aux_sweep_follows_its_row_after_the_menu_tree_shifts() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    let key = bind_aux2_to_bus_delay_mix(&mut runner);
    turn_aux2(&mut runner);
    let first = runner.menu.root.children[0].clone();
    runner.menu.root.children.insert(0, first);

    turn_aux2(&mut runner);

    let mix = runner.menu.number_for_key(key).unwrap();
    assert!(mix < 34, "{mix}");
    assert_eq!(runner.fx_buses[0].slots[0].params["mixPct"], mix);
}

#[test]
pub(crate) fn mod_delay_depth_row_stops_where_base_plus_depth_reaches_100_ms() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.fx_buses[0].slots[0].fx_type = "chorus".into();
    runner.fx_buses[0].slots[0].params =
        json!({ "mixPct": 50, "rateHz": 0.8, "depthMs": 40.0, "baseMs": 60.0, "feedback": 0.0 });
    runner.rebuild_menu();
    let depth = "mixer.buses.0.slot1.chorus.depthMs";
    let depth_max = |runner: &NativeRunner| match runner.menu.item_for_key(depth).unwrap().value {
        crate::native_menu::NativeMenuValue::Number { value, max, .. } => (value, max),
        _ => panic!("Depth is a number row"),
    };
    assert_eq!(depth_max(&runner), (400, 400));

    assert!(runner
        .menu
        .focus_item_key("mixer.buses.0.slot1.chorus.baseMs"));
    runner.menu.state.editing = true;
    turn_main(&mut runner, 100);
    assert_eq!(runner.fx_buses[0].slots[0].params["baseMs"], json!(80.0));
    assert_eq!(depth_max(&runner), (200, 200));
    assert_eq!(runner.menu.current_label(), Some("Base"));
    assert!(runner.menu.state.editing);
}

#[test]
pub(crate) fn a_mapped_base_moves_the_depth_row_top_like_its_menu_edit() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.fx_buses[0].slots[0].fx_type = "chorus".into();
    runner.fx_buses[0].slots[0].params =
        json!({ "mixPct": 50, "rateHz": 0.8, "depthMs": 10.0, "baseMs": 60.0, "feedback": 0.0 });
    runner.aux_bindings[0] = Some(NativeAuxBinding {
        turn_key: Some("mixer.buses.0.slot1.chorus.baseMs".into()),
        press_action: None,
    });
    runner.rebuild_menu();
    let _ = runner.messages_with_snapshot().unwrap();
    let depth_top = |runner: &NativeRunner| match runner
        .menu
        .item_for_key("mixer.buses.0.slot1.chorus.depthMs")
        .unwrap()
        .value
    {
        crate::native_menu::NativeMenuValue::Number { max, .. } => max,
        _ => panic!("Depth is a number row"),
    };
    assert_eq!(depth_top(&runner), 400);
    device_input(
        &mut runner,
        json!({ "type": "encoder_turn", "id": "aux1", "delta": 20 }),
    );
    let base = runner.fx_buses[0].slots[0].params["baseMs"]
        .as_f64()
        .unwrap();
    assert!(base > 60.0, "{base}");
    assert_eq!(depth_top(&runner), ((100.0 - base) * 10.0).round() as i32);
}
