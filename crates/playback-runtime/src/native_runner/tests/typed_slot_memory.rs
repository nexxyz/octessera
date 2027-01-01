//! Every typed slot remembers each type's values across switches, saves the types it is not
//! using as their differences from the defaults, leaves bindings to them inactive with a toast,
//! and puts its active type back to the defaults from its Defaults row.

use super::audio_restart_persistence::{enter_edit, press, turn};
use super::binding_fixtures::number_binding;
use super::in_place_menu_actions::confirm_key;
use super::in_place_menu_rows::runner_with_instrument;
use super::*;

fn toast(runner: &NativeRunner) -> Option<&str> {
    runner
        .display
        .toast
        .as_ref()
        .map(|toast| toast.message.as_str())
}

fn switch_instrument(runner: &mut NativeRunner, detents: i32) {
    enter_edit(runner, "instruments.0.type");
    turn(runner, detents);
    press(runner);
}

/// A Synth on I1 with an edited Osc 1 Level, bound on Aux 1 and Play X.
fn bound_synth() -> NativeRunner {
    let mut runner = runner_with_instrument("synth");
    let key = "instruments.0.synth.osc1.levelPct";
    Arc::make_mut(&mut runner.instruments[0].synth_config)["osc1"]["levelPct"] = json!(41);
    runner.aux_bindings[0] = Some(NativeAuxBinding {
        turn_key: Some(key.into()),
        press_action: None,
    });
    runner.xy.x_binding = Some(number_binding(key, "Level", 0, 100, 1));
    runner.rebuild_menu();
    runner
}

#[test]
fn an_instrument_switch_remembers_each_type_and_counts_the_bindings_it_leaves() {
    let mut runner = bound_synth();
    switch_instrument(&mut runner, 3);
    assert_eq!(runner.instruments[0].kind, InstrumentType::Fm);
    assert_eq!(toast(&runner), Some("2 bindings not active"));
    assert_eq!(
        runner.instruments[0].fm_config.as_ref(),
        &fm_default_config()
    );
    Arc::make_mut(&mut runner.instruments[0].fm_config)["index"] = json!(12);

    switch_instrument(&mut runner, -3);
    assert_eq!(runner.instruments[0].kind, InstrumentType::Synth);
    assert_eq!(runner.instruments[0].synth_config["osc1"]["levelPct"], 41);
    assert_eq!(runner.instruments[0].fm_config["index"], 12);
    assert!(runner.aux_bindings[0].is_some() && runner.xy.x_binding.is_some());

    switch_instrument(&mut runner, 3);
    runner.display.toast = None;
    switch_instrument(&mut runner, 1);
    assert_eq!(runner.instruments[0].kind, InstrumentType::Pluck);
    assert_eq!(toast(&runner), None, "no binding sits on FM");
}

#[test]
fn a_patch_saves_unused_instrument_types_as_their_differences_and_loads_them_back() {
    let mut runner = bound_synth();
    let slot = &mut runner.instruments[0];
    Arc::make_mut(&mut slot.fm_config)["index"] = json!(12);
    Arc::make_mut(&mut slot.pluck_config)["amp"]["gainPct"] = json!(41);
    slot.midi_drum.settings.gate.ms = 500;
    let patch = runner
        .capture_config_snapshot()
        .into_local_patch_payload()
        .unwrap();
    let instrument = &patch["runtimeConfig"]["instruments"][0];
    assert_eq!(
        instrument["synth"],
        runner.instruments[0].synth_config.as_ref().clone()
    );
    assert_eq!(instrument["fm"], json!({ "index": 12 }));
    assert_eq!(instrument["pluck"], json!({ "amp": { "gainPct": 41 } }));
    assert_eq!(instrument["midiDrum"], json!({ "gateMs": 500 }));
    for unused in ["drum", "midi"] {
        assert!(instrument.get(unused).is_none(), "{unused}");
    }
    assert!(instrument["sample"].get("slots").is_none());

    let mut loaded = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    loaded.apply_patch_payload_preserving_device(patch).unwrap();
    assert_eq!(loaded.instruments[0], runner.instruments[0]);
    assert_eq!(loaded.instruments[1], runner.instruments[1]);
}

#[test]
fn the_defaults_row_asks_then_resets_only_the_playing_type() {
    let mut runner = bound_synth();
    Arc::make_mut(&mut runner.instruments[0].fm_config)["index"] = json!(12);
    let fresh = NativeInstrumentSlot::new(0);
    confirm_key(&mut runner, "instruments.0.typeDefaults");
    assert_eq!(runner.instruments[0].synth_config, fresh.synth_config);
    assert_eq!(runner.instruments[0].fm_config["index"], 12);
    assert!(runner.aux_bindings[0].is_some() && runner.xy.x_binding.is_some());
    assert_eq!(toast(&runner), Some("Defaults loaded: Synth"));
}

#[test]
fn the_defaults_row_keeps_samples_and_stamped_tiles() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner
        .apply_config_payload(crate::desktop_default_config())
        .unwrap();
    let sampler = &runner.instruments[1];
    assert_eq!(sampler.kind, InstrumentType::Sampler);
    let paths = sampler.sample_paths.clone();
    let stamps = sampler.sample_assignments.clone();
    assert!(!stamps.is_empty());
    runner.instruments[1].sample_gain_pct = 33;
    confirm_key(&mut runner, "instruments.1.typeDefaults");
    let sampler = &runner.instruments[1];
    assert_eq!(
        sampler.sample_gain_pct,
        NativeInstrumentSlot::new(1).sample_gain_pct
    );
    assert_eq!(sampler.sample_paths, paths);
    assert_eq!(sampler.sample_assignments, stamps);
}

#[test]
fn a_midi_defaults_row_keeps_enabled_and_channel_and_says_so() {
    let mut runner = runner_with_instrument("midi");
    let slot = &mut runner.instruments[0];
    (slot.midi_enabled, slot.midi_channel, slot.midi_velocity) = (false, 7, 40);
    runner.rebuild_menu();
    super::in_place_menu_actions::press_key(&mut runner, "instruments.0.typeDefaults");
    let dialog = runner
        .display
        .confirm_dialog
        .as_ref()
        .unwrap()
        .lines
        .join(" ");
    assert!(dialog.ends_with("Enabled and Channel stay."), "{dialog}");
    turn(&mut runner, 1);
    press(&mut runner);
    let slot = &runner.instruments[0];
    let fresh = NativeInstrumentSlot::new(0);
    assert_eq!(
        (slot.midi_enabled, slot.midi_channel, slot.midi_velocity),
        (false, 7, fresh.midi_velocity)
    );

    let mut runner = runner_with_instrument("midi_drum");
    let drum = &mut runner.instruments[0].midi_drum.settings;
    (drum.enabled, drum.channel, drum.gate.ms) = (true, 3, 500);
    runner.rebuild_menu();
    super::in_place_menu_actions::press_key(&mut runner, "instruments.0.typeDefaults");
    let dialog = runner
        .display
        .confirm_dialog
        .as_ref()
        .unwrap()
        .lines
        .join(" ");
    assert!(
        dialog.ends_with("Stamps, Enabled and Channel stay."),
        "{dialog}"
    );
    turn(&mut runner, 1);
    press(&mut runner);
    let drum = &runner.instruments[0].midi_drum.settings;
    let fresh = NativeInstrumentSlot::new(0).midi_drum.settings;
    assert_eq!(
        (drum.enabled, drum.channel, drum.gate.ms),
        (true, 3, fresh.gate.ms)
    );
}

#[test]
fn the_defaults_row_binds_nothing() {
    let mut runner = bound_synth();
    assert!(runner.menu.focus_item_key("instruments.0.typeDefaults"));
    assert_eq!(runner.menu.current_binding_target(), (None, None));
}

fn switch_fx(runner: &mut NativeRunner, key: &str, fx_type: &str) {
    let mut deltas = BTreeMap::new();
    runner.apply_param_binding_value(key, json!(fx_type), &mut deltas);
}

#[test]
fn an_fx_slot_switch_remembers_each_effect_and_counts_the_bindings_it_leaves() {
    for (type_key, prefix) in [
        ("mixer.buses.0.slot1.type", "mixer.buses.0.slot1"),
        ("mixer.master.slots.0.type", "mixer.master.slots.0"),
    ] {
        let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
        switch_fx(&mut runner, type_key, "distortion");
        let drive = format!("{prefix}.distortion.drive");
        runner.aux_bindings[0] = Some(NativeAuxBinding {
            turn_key: Some(drive.clone()),
            press_action: None,
        });
        let mut deltas = BTreeMap::new();
        runner.apply_param_binding_value(&drive, json!(31), &mut deltas);
        runner.display.toast = None;

        switch_fx(&mut runner, type_key, "saturator");
        assert_eq!(toast(&runner), Some("1 binding not active"), "{prefix}");
        let saturator = fx_default_params("saturator");
        let params = |runner: &NativeRunner| match prefix {
            "mixer.buses.0.slot1" => runner.fx_buses[0].slots[0].params.clone(),
            _ => runner.global_fx[0].params.clone(),
        };
        assert_eq!(params(&runner), saturator, "{prefix}");
        runner.apply_param_binding_value(&drive, json!(5), &mut deltas);
        assert_eq!(
            params(&runner),
            saturator,
            "an inactive binding writes nothing"
        );

        switch_fx(&mut runner, type_key, "distortion");
        assert_eq!(params(&runner)["drive"], 3.1, "{prefix}");
        assert!(runner.aux_bindings[0].is_some());

        let patch = runner.patch_payload().unwrap();
        let mut loaded = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
        loaded.apply_patch_payload_preserving_device(patch).unwrap();
        assert_eq!(loaded.patch_payload(), runner.patch_payload(), "{prefix}");
    }
}

#[test]
fn a_patch_saves_an_unused_effect_only_where_it_differs() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    switch_fx(&mut runner, "mixer.buses.0.slot1.type", "reverb");
    switch_fx(&mut runner, "mixer.buses.0.slot1.type", "delay");
    let mut deltas = BTreeMap::new();
    runner.apply_param_binding_value("mixer.buses.0.slot1.delay.mixPct", json!(12), &mut deltas);
    switch_fx(&mut runner, "mixer.buses.0.slot1.type", "chorus");
    let slot = &runner.patch_payload().unwrap()["runtimeConfig"]["mixer"]["buses"][0]["slot1"];
    assert_eq!(slot["type"], "chorus");
    assert_eq!(slot["chorus"], fx_default_params("chorus"));
    assert_eq!(slot["delay"], json!({ "mixPct": 12 }));
    assert!(slot.get("reverb").is_none());
}

#[test]
fn an_fx_defaults_row_resets_only_the_playing_effect() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    switch_fx(&mut runner, "mixer.buses.0.slot1.type", "reverb");
    let mut deltas = BTreeMap::new();
    runner.apply_param_binding_value("mixer.buses.0.slot1.reverb.mixPct", json!(9), &mut deltas);
    switch_fx(&mut runner, "mixer.buses.0.slot1.type", "delay");
    runner.apply_param_binding_value("mixer.buses.0.slot1.delay.mixPct", json!(9), &mut deltas);
    runner.rebuild_menu();
    confirm_key(&mut runner, "mixer.buses.0.slot1.typeDefaults");
    assert_eq!(
        runner.fx_buses[0].slots[0].params,
        fx_default_params("delay")
    );
    assert_eq!(toast(&runner), Some("Defaults loaded: Delay"));
    switch_fx(&mut runner, "mixer.buses.0.slot1.type", "reverb");
    assert_eq!(runner.fx_buses[0].slots[0].params["mixPct"], 9);
}

#[test]
fn the_play_fx_editor_remembers_each_type_and_saves_the_unused_ones_as_differences() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    let mut deltas = BTreeMap::new();
    switch_fx(&mut runner, "play.fx.type", "freeze");
    runner.aux_bindings[0] = Some(NativeAuxBinding {
        turn_key: Some("play.fx.freeze.releaseMs".into()),
        press_action: None,
    });
    runner.apply_param_binding_value("play.fx.freeze.releaseMs", json!(900), &mut deltas);
    runner.display.toast = None;

    switch_fx(&mut runner, "play.fx.type", "wash");
    assert_eq!(toast(&runner), Some("1 binding not active"));
    assert_eq!(runner.play_fx_selected.params["releaseMs"], 2500);
    runner.apply_param_binding_value("play.fx.freeze.releaseMs", json!(40), &mut deltas);
    assert_eq!(runner.play_fx_selected.params["releaseMs"], 2500);

    let patch = runner.patch_payload().unwrap();
    let selected = &patch["runtimeConfig"]["playFx"]["selected"];
    assert_eq!(selected["fxType"], "wash");
    assert_eq!(selected["freeze"], json!({ "releaseMs": 900 }));
    assert!(selected.get("params").is_none());
    let mut loaded = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    loaded.apply_patch_payload_preserving_device(patch).unwrap();
    assert_eq!(loaded.patch_payload(), runner.patch_payload());

    switch_fx(&mut loaded, "play.fx.type", "freeze");
    assert_eq!(loaded.play_fx_selected.params["releaseMs"], 900);
    loaded.rebuild_menu();
    confirm_key(&mut loaded, "play.fx.typeDefaults");
    assert_eq!(loaded.play_fx_selected.params["releaseMs"], 500);
    assert_eq!(toast(&loaded), Some("Defaults loaded: Freeze"));
}

const LIFE_INTERVAL: &str = "layers.0.build.life.randomTickInterval";

fn set_life_interval(runner: &mut NativeRunner, interval: i64) {
    runner
        .apply_layer_behavior_config_deltas(0, &[("randomTickInterval".into(), json!(interval))])
        .unwrap();
}

#[test]
fn a_layer_remembers_each_behavior_and_saves_the_unused_ones_as_differences() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    set_life_interval(&mut runner, 9);
    runner.aux_bindings[0] = Some(NativeAuxBinding {
        turn_key: Some(LIFE_INTERVAL.into()),
        press_action: None,
    });
    runner.display.toast = None;

    select_behavior(&mut runner, "brain");
    assert_eq!(toast(&runner), Some("1 binding not active"));
    let build = &runner.patch_payload().unwrap()["runtimeConfig"]["layers"][0]["build"];
    assert_eq!(build["behaviorId"], "brain");
    assert!(build["brain"].is_object());
    assert_eq!(build["life"]["randomTickInterval"], 9);
    let defaults = super::super::behavior_settings::behavior_default_settings("life");
    for (field, value) in build["life"].as_object().unwrap() {
        assert_ne!(
            defaults.get(field),
            Some(value),
            "{field} saves at its default"
        );
    }

    let mut loaded = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    loaded
        .apply_patch_payload_preserving_device(runner.patch_payload().unwrap())
        .unwrap();
    assert_eq!(loaded.patch_payload(), runner.patch_payload());
    select_behavior(&mut loaded, "life");
    assert_eq!(loaded.menu.number_for_key(LIFE_INTERVAL), Some(9));
}

#[test]
fn a_behavior_defaults_row_resets_its_settings_and_keeps_the_world() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    set_life_interval(&mut runner, 9);
    runner.layers[0]
        .engine
        .on_input(DeviceInput::GridPress { x: 2, y: 3 });
    let cells = runner.active_engine().serialized_state().unwrap()["cells"].clone();
    runner.rebuild_menu();

    confirm_key(&mut runner, "behavior.typeDefaults");
    let defaults = super::super::behavior_settings::behavior_default_settings("life");
    assert_eq!(
        runner.menu.number_for_key(LIFE_INTERVAL).map(i64::from),
        defaults["randomTickInterval"].as_i64()
    );
    assert_eq!(
        runner.active_engine().serialized_state().unwrap()["cells"],
        cells
    );
    assert_eq!(toast(&runner), Some("Defaults loaded: life"));
}

#[test]
fn a_behavior_switched_away_remembers_the_block_a_patch_saves_for_it() {
    // A layer that starts on the Looper holds no settings of its own: its world has them.
    let mut runner = NativeRunner::new(NativeRunnerConfig {
        behavior_id: "looper".into(),
        ..NativeRunnerConfig::default()
    })
    .unwrap();
    let looper = platform_core::get_native_behavior("looper").unwrap();
    runner
        .replace_layer_engine_with_config(0, looper, json!({ "lengthSteps": 8 }), None)
        .unwrap();
    assert!(runner.layers[0].behavior_config.is_null());
    let saved =
        runner.patch_payload().unwrap()["runtimeConfig"]["layers"][0]["build"]["looper"].clone();
    assert_eq!(saved["lengthSteps"], 8);

    select_behavior(&mut runner, "life");
    let remembered = runner.layers[0]
        .behavior_memory
        .members()
        .find(|(id, _)| *id == "looper")
        .map(|(_, block)| block.clone());
    assert_eq!(remembered, Some(saved));
    select_behavior(&mut runner, "looper");
    let world = runner.serialized_state_for_layer(0).unwrap();
    assert_eq!(world["lengthSteps"], 8);
}

#[test]
fn a_behavior_left_at_its_defaults_is_not_remembered() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    select_behavior(&mut runner, "life");
    select_behavior(&mut runner, "brain");
    assert_eq!(runner.layers[0].behavior_memory.members().count(), 0);
    select_behavior(&mut runner, "life");
    set_life_interval(&mut runner, 9);
    select_behavior(&mut runner, "brain");
    let remembered = runner.layers[0]
        .behavior_memory
        .members()
        .map(|(id, _)| id.as_str())
        .collect::<Vec<_>>();
    assert_eq!(remembered, ["life"]);
}

#[test]
fn no_type_name_collides_with_a_member_of_its_slot() {
    let build = ["behaviorId", "savedState", "stepRate", "seeded", "listenTo"];
    for behavior in platform_core::list_native_behavior_ids() {
        assert!(!build.contains(behavior), "behavior {behavior}");
    }
    let fx_types = crate::native_menu::FX_BUS_SLOT_OPTIONS
        .iter()
        .chain(crate::native_menu::GLOBAL_FX_SLOT_OPTIONS);
    for fx_type in fx_types {
        assert_ne!(*fx_type, "type", "FX type {fx_type}");
    }
    for fx_type in crate::native_runner::play_fx::config::play_fx_types() {
        assert!(
            !["fxType", "targetKey"].contains(&fx_type),
            "Play FX type {fx_type}"
        );
    }
}

#[test]
fn a_patch_without_a_block_for_the_behavior_a_layer_keeps_loads_its_defaults() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    select_behavior(&mut runner, "life");
    let mut patch = runner
        .capture_config_snapshot()
        .into_local_patch_payload()
        .unwrap();
    let build = patch
        .pointer_mut("/runtimeConfig/layers/0/build")
        .and_then(Value::as_object_mut)
        .unwrap();
    build.remove("life");
    build.remove("savedState");
    set_life_interval(&mut runner, 9);

    runner.apply_patch_payload_preserving_device(patch).unwrap();

    let defaults = super::super::behavior_settings::behavior_default_settings("life");
    assert_eq!(
        runner
            .serialized_state_for_layer(0)
            .unwrap()
            .get("randomTickInterval"),
        defaults.get("randomTickInterval")
    );
    assert_eq!(runner.layers[0].behavior_config, defaults);
}
