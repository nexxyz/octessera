use super::*;

#[test]
pub(crate) fn config_payload_includes_complete_sample_and_fx_param_shapes() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    let mut payload = runner.config_payload();

    assert_eq!(
        payload["runtimeConfig"]["instruments"][0]["sample"]["baseVelocity"],
        96
    );
    assert_eq!(
        payload["runtimeConfig"]["instruments"][0]["midi"]["velocity"],
        100
    );
    assert_eq!(
        payload["runtimeConfig"]["instruments"][0]["midi"]["channel"],
        1
    );
    assert!(payload["runtimeConfig"]["instruments"][0]["sample"]["ampEnv"].is_object());
    assert!(payload["runtimeConfig"]["instruments"][0]["sample"]["filter"].is_object());
    assert!(payload["runtimeConfig"]["instruments"][0]["sample"]["filterEnv"].is_object());
    assert!(payload["runtimeConfig"]["mixer"]["buses"][0]["slot1"]["type"].is_string());
    assert!(payload["runtimeConfig"]["mixer"]["master"]["slots"][0]["type"].is_string());

    payload["runtimeConfig"]["instruments"][0]["sample"]["baseVelocity"] = json!(72);
    let sample = &mut payload["runtimeConfig"]["instruments"][0]["sample"];
    sample["ampEnv"]["attackMs"] = json!(11);
    sample["filter"]["type"] = json!("highpass");
    sample["filter"]["cutoffHz"] = json!(1200);
    sample["filterEnv"]["releaseMs"] = json!(222);
    let midi = &mut payload["runtimeConfig"]["instruments"][0]["midi"];
    midi["enabled"] = json!(false);
    midi["channel"] = json!(7);
    midi["velocity"] = json!(66);
    payload["runtimeConfig"]["mixer"]["buses"][0]["slot1"] =
        json!({ "type": "delay", "delay": { "timeMs": 333, "feedback": 0.42, "mixPct": 44 } });
    payload["runtimeConfig"]["mixer"]["master"]["slots"][0] =
        json!({ "type": "distortion", "distortion": { "drive": 3.5, "clip": 0.75, "mixPct": 88 } });
    runner.apply_config_payload(payload).unwrap();
    assert_eq!(runner.instruments[0].sample_base_velocity, 72);
    assert_eq!(runner.instruments[0].sample_amp_env["attackMs"], 11);
    assert_eq!(runner.instruments[0].sample_filter["type"], "highpass");
    assert_eq!(runner.instruments[0].sample_filter_env["releaseMs"], 222);
    assert_eq!(runner.instruments[0].midi_velocity, 66);
    assert_eq!(runner.instruments[0].midi_channel, 7);
    assert_eq!(runner.fx_buses[0].slots[0].params["feedback"], 0.42);
    assert_eq!(runner.global_fx[0].params["drive"], 3.5);
    let round_trip = runner.config_payload();
    assert_eq!(
        round_trip["runtimeConfig"]["mixer"]["buses"][0]["slot1"]["delay"]["timeMs"],
        333
    );
    assert_eq!(
        round_trip["runtimeConfig"]["mixer"]["master"]["slots"][0]["distortion"]["clip"],
        0.75
    );
}

#[test]
pub(crate) fn interactive_exclusive_claim_conflict_is_transactional() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    let exclusive = numeric_binding("mixer.buses.0.slot1.delay.timeMs", 0, 2000);
    runner.set_param_binding_target("param:0:x:0", Some(exclusive.clone()));
    assert!(runner.layers[0].param_mods.slots(ModulationAxis::X)[0].is_some());
    assert!(runner.menu.focus_item_key("param:0:y:0"));
    let before_payload = runner.config_payload();
    let before_revision = runner.config_revision;
    let before_dirty = runner.dirty_revision;
    let before_autosave = runner.pending.pending_autosave_payload_due_at;
    let before_focus = runner.menu.current_focus_path();

    runner.set_param_binding_target("param:0:y:0", Some(exclusive));

    assert!(runner.layers[0].param_mods.slots(ModulationAxis::Y)[0].is_none());
    assert_eq!(runner.config_payload(), before_payload);
    assert_eq!(runner.config_revision, before_revision);
    assert_eq!(runner.dirty_revision, before_dirty);
    assert_eq!(
        runner.pending.pending_autosave_payload_due_at,
        before_autosave
    );
    assert_eq!(runner.menu.current_focus_path(), before_focus);
    assert_eq!(
        runner
            .display
            .toast
            .as_ref()
            .map(|toast| toast.message.as_str()),
        Some("Already on another control. Clear that first.")
    );
}

#[test]
pub(crate) fn physical_global_lfo_assignment_refreshes_labels_and_survives_reload() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    let action_key = "linkLfos.0.target.instruments.0.mixer.volume";
    assert!(runner.menu.focus_item_key(action_key));
    device_input(
        &mut runner,
        json!({ "type": "encoder_press", "id": "main" }),
    );

    assert_eq!(
        runner.link_lfos[0]
            .target
            .as_ref()
            .map(|binding| binding.key.as_str()),
        Some("instruments.0.mixer.volume")
    );
    assert!(runner
        .menu
        .current_label()
        .is_some_and(|label| label.contains("Volume")));

    let payload = runner.config_payload();
    let mut restored = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    restored.apply_config_payload(payload).unwrap();
    assert_eq!(
        restored.link_lfos[0]
            .target
            .as_ref()
            .map(|binding| binding.key.as_str()),
        Some("instruments.0.mixer.volume")
    );
}

#[test]
pub(crate) fn physical_layer_and_play_xy_assignments_refresh_and_round_trip() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    for action_key in [
        "param:0:x:0.instruments.0.mixer.volume",
        "xy:x.instruments.0.mixer.pan",
    ] {
        assert!(runner.menu.focus_item_key(action_key));
        device_input(
            &mut runner,
            json!({ "type": "encoder_press", "id": "main" }),
        );
    }

    assert_eq!(
        runner.layers[0].param_mods.slots_mut(ModulationAxis::X)[0]
            .as_ref()
            .map(|binding| binding.key.as_str()),
        Some("instruments.0.mixer.volume")
    );
    assert_eq!(
        runner
            .xy
            .x_binding
            .as_ref()
            .map(|binding| binding.key.as_str()),
        Some("instruments.0.mixer.pan")
    );
    let mut restored = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    restored
        .apply_config_payload(runner.config_payload())
        .unwrap();
    assert_eq!(
        restored.layers[0].param_mods.slots_mut(ModulationAxis::X)[0]
            .as_ref()
            .map(|binding| binding.key.as_str()),
        Some("instruments.0.mixer.volume")
    );
    assert_eq!(
        restored
            .xy
            .x_binding
            .as_ref()
            .map(|binding| binding.key.as_str()),
        Some("instruments.0.mixer.pan")
    );
}

#[test]
pub(crate) fn physical_link_entry_selects_active_layer_by_stable_label() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.active_layer_index = 1;
    let link_index = runner
        .menu
        .root
        .children
        .iter()
        .position(|item| item.label == "Link")
        .unwrap();
    runner.menu.state.cursor = link_index;
    device_input(
        &mut runner,
        json!({ "type": "encoder_press", "id": "main" }),
    );

    assert_eq!(runner.menu.current_label(), Some("L2: life"));
}
