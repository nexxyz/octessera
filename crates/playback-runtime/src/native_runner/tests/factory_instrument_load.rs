use super::*;
use crate::native_menu::{FactoryLoadKind, PlatformAction};

fn factory_load(kind: FactoryLoadKind, slot: usize, id: &str) -> NativeMenuAction {
    NativeMenuAction::PlatformEffect(PlatformAction::FactoryInstrumentLoad {
        kind,
        slot,
        id: id.into(),
    })
}

fn press(runner: &mut NativeRunner) -> Vec<RunnerMessage> {
    device_input(runner, json!({ "type": "encoder_press", "id": "main" }))
}

fn open_action(runner: &mut NativeRunner, key: &str) -> Vec<RunnerMessage> {
    let menu_key = key.replace(':', ".");
    assert!(runner.menu.focus_item_key(&menu_key), "menu key {menu_key}");
    press(runner)
}

fn audio(messages: &[RunnerMessage]) -> Vec<&RuntimeAudioCommand> {
    messages
        .iter()
        .flat_map(|message| match message {
            RunnerMessage::AudioCommands { commands } => commands.iter().collect::<Vec<_>>(),
            _ => Vec::new(),
        })
        .collect()
}

#[test]
fn factory_load_cancel_and_back_do_not_change_patch_or_send_audio() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    let _ = runner.messages_with_snapshot().unwrap();
    for (kind, key) in [
        ("fm", "fm.preset:0:bell"),
        ("pluck", "pluck.preset:0:steel"),
        ("sampler", "sample.kit:0:sdbkit"),
        ("drum", "drum.kit:0:heavy"),
        ("synth", "synth.preset:0:saw_lead"),
    ] {
        runner.instruments[0].kind = InstrumentType::from_wire_name(kind).unwrap();
        runner.rebuild_menu();
        let before = runner.config_payload();
        for use_back in [false, true] {
            let opened = open_action(&mut runner, key);
            assert!(audio(&opened).is_empty());
            let dialog = runner.display.confirm_dialog.as_ref().unwrap();
            assert_eq!(dialog.cursor, 0);
            assert_eq!(dialog.options, ["Cancel", "Confirm"]);
            assert!(dialog.lines.join(" ").contains("I1"));
            let closed = device_input(
                &mut runner,
                if use_back {
                    json!({"type":"button_a", "pressed":true})
                } else {
                    json!({"type":"encoder_press", "id":"main"})
                },
            );
            assert!(runner.display.confirm_dialog.is_none());
            assert!(audio(&closed).is_empty());
            assert_eq!(runner.config_payload(), before);
        }
    }
}

#[test]
fn factory_load_confirm_replaces_one_slot_only_and_schedules_autosave() {
    for (kind, key, field, value) in [
        ("fm", "fm.preset:2:bell", "fm", "3"),
        ("pluck", "pluck.preset:2:steel", "pluck", "2840"),
        (
            "sampler",
            "sample.kit:2:synthkit",
            "sample",
            "samples/Drum/kick/synthkit-kick.wav",
        ),
        ("drum", "drum.kit:2:tight", "drum", "260"),
        ("synth", "synth.preset:2:organ", "synth", "sine"),
    ] {
        let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
        runner.auto_save_default = true;
        let _ = runner.messages_with_snapshot().unwrap();
        runner.instruments[2].kind = InstrumentType::from_wire_name(kind).unwrap();
        runner.instruments[2].name =
            derive_instrument_name(2, InstrumentType::from_wire_name(kind).unwrap());
        runner.instruments[2].volume = 37;
        runner.instruments[2].pan_pos = 3;
        runner.instruments[2].route = MixerRoute::FxBus(1);
        runner.instruments[2].note_behavior = NoteBehavior::Hold;
        let before = runner.instruments.clone();
        runner.rebuild_menu();
        let opened = open_action(&mut runner, key);
        assert!(audio(&opened).is_empty());
        let confirmed = confirm_current_dialog(&mut runner);
        let commands = audio(&confirmed);
        assert!(
            matches!(commands.as_slice(), [RuntimeAudioCommand::SetInstrumentSlot { instrument_slot: 2, generation: 1, config }] if config["type"] == kind && config["mixer"]["volume"] == 37),
            "{key}: {commands:?}"
        );
        let current = &runner.instruments[2];
        assert_eq!(current.volume, before[2].volume);
        assert_eq!(current.pan_pos, before[2].pan_pos);
        assert_eq!(current.route, before[2].route);
        assert_eq!(current.note_behavior, before[2].note_behavior);
        assert_eq!(
            current.name,
            derive_instrument_name(2, InstrumentType::from_wire_name(kind).unwrap())
        );
        assert_eq!(&runner.instruments[..2], &before[..2]);
        assert_eq!(&runner.instruments[3..], &before[3..]);
        assert!(runner.config_dirty);
        assert!(runner.pending.pending_autosave_payload_due_at.is_some());
        let loaded = match field {
            "fm" => current.fm_config["ratio"].as_str().unwrap().to_string(),
            "pluck" => current.pluck_config["decayMs"].to_string(),
            "sample" => current.sample_paths[0].clone().unwrap(),
            "drum" => current.drum_config["voices"][0]["decayMs"].to_string(),
            _ => current.synth_config["osc1"]["waveform"]
                .as_str()
                .unwrap()
                .into(),
        };
        assert_eq!(loaded, value, "{key}");
        runner.make_deferred_work_due_now();
        let saved = runner.flush_deferred_menu_apply().unwrap();
        assert!(saved.iter().any(|message| matches!(message, RunnerMessage::PlatformEffects { effects } if effects.iter().any(|effect| matches!(effect, RuntimePlatformEffect::StoreSaveDefault { mode, .. } if matches!(mode, Some(crate::DefaultSaveMode::Deferred)))))));
    }
}

#[test]
fn custom_names_and_inactive_type_blocks_survive_factory_loads_and_portable_roundtrip() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    let slot = &mut runner.instruments[1];
    slot.auto_name = false;
    slot.name = "My Noise".into();
    Arc::make_mut(&mut slot.fm_config)["index"] = json!(97);
    Arc::make_mut(&mut slot.pluck_config)["brightnessPct"] = json!(1);
    Arc::make_mut(&mut slot.synth_config)["osc1"]["levelPct"] = json!(4);
    slot.sample_assignments.push(NativeSampleAssignment {
        x: 3,
        y: 0,
        sample_slot: 7,
        level: Some("high".into()),
        tune_semis: 0,
        tune_cents: 0,
    });
    slot.selected_sample_slot = 6;
    slot.sample_tune_semis = -7;
    slot.sample_velocity_levels_enabled = true;
    Arc::make_mut(&mut slot.drum_config)["assignments"] = json!([{ "x": 5, "y": 2, "voice": 7, "tuneSemis": -24 }, { "x": 0, "y": 0, "voice": 0, "tuneSemis": 24 }]);
    Arc::make_mut(&mut slot.drum_config)["filter"]["resonance"] = json!(65);
    let original = slot.clone();

    for (kind, id) in [
        (FactoryLoadKind::FmPreset, "soft_keys"),
        (FactoryLoadKind::PluckPreset, "nylon"),
        (FactoryLoadKind::SampleKit, "distkit"),
        (FactoryLoadKind::DrumKit, "heavy"),
    ] {
        runner
            .execute_confirmed_action(factory_load(kind, 1, id))
            .unwrap();
    }
    let current = &runner.instruments[1];
    assert_eq!(current.name, "My Noise");
    assert_eq!(current.synth_config, original.synth_config);
    assert_eq!(current.fm_config["ratio"], "1");
    assert_eq!(current.pluck_config["brightnessPct"], 35);
    assert_eq!(current.sample_assignments, original.sample_assignments);
    assert_eq!(current.selected_sample_slot, original.selected_sample_slot);
    assert_eq!(current.sample_tune_semis, original.sample_tune_semis);
    assert_eq!(
        current.sample_gain_pct, original.sample_gain_pct,
        "a load keeps the slot's Gain"
    );
    assert_eq!(
        current.sample_velocity_levels_enabled,
        original.sample_velocity_levels_enabled
    );
    assert_eq!(
        current.drum_config["assignments"],
        original.drum_config["assignments"]
    );
    assert_eq!(
        current.drum_config["filter"],
        crate::native_runner::drum_config::drum_default_config()["filter"],
        "a kit replaces the filter"
    );
    assert_eq!(current.drum_config["voices"][0]["tuneSemis"], -4);
    let patch = portable_patch_projection(&runner.config_payload()).unwrap();
    let mut loaded = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    loaded
        .apply_patch_payload_preserving_device(patch.clone())
        .unwrap();
    assert_eq!(loaded.instruments[1], runner.instruments[1]);
    assert_eq!(
        portable_patch_projection(&loaded.config_payload()).unwrap(),
        patch
    );
}

#[test]
fn unknown_catalog_ids_and_invalid_slots_leave_patch_and_audio_unchanged() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    let before = runner.config_payload();
    for (kind, slot, id) in [
        (FactoryLoadKind::FmPreset, 0, "missing"),
        (FactoryLoadKind::PluckPreset, 0, "missing"),
        (FactoryLoadKind::SampleKit, 0, "missing"),
        (FactoryLoadKind::DrumKit, 0, "missing"),
        (FactoryLoadKind::SampleKit, 8, "sdbkit"),
        (FactoryLoadKind::SynthPreset, 0, "missing"),
    ] {
        let result = runner
            .execute_confirmed_action(factory_load(kind, slot, id))
            .unwrap();
        assert!(result.is_none());
        assert_eq!(runner.config_payload(), before, "{kind:?} {slot} {id}");
        assert!(
            runner
                .display
                .toast
                .as_ref()
                .unwrap()
                .message
                .contains("Unknown")
                || runner
                    .display
                    .toast
                    .as_ref()
                    .unwrap()
                    .message
                    .contains("rejected")
        );
        assert!(!runner.outbox.has_audio_commands());
    }
}

/// A factory Drum kit on a Hold Synth slot makes it a Drum that never holds its keys.
#[test]
fn a_factory_drum_kit_on_a_hold_slot_holds_no_keys() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.instruments[1].note_behavior = NoteBehavior::Hold;
    assert!(crate::native_runner::modulation::tile_routing::holds_keys(
        &runner.instruments[1]
    ));
    runner
        .execute_confirmed_action(factory_load(FactoryLoadKind::DrumKit, 1, "heavy"))
        .unwrap();
    assert_eq!(runner.instruments[1].kind, InstrumentType::Drum);
    assert!(!crate::native_runner::modulation::tile_routing::holds_keys(
        &runner.instruments[1]
    ));
}

/// Every preset and kit load follows one rule: it replaces the sound, its filter and its
/// envelopes, and keeps the slot's Gain.
#[test]
fn every_load_replaces_sound_filter_and_envelopes_and_keeps_gain() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    let slot = &mut runner.instruments[0];
    slot.synth_gain_pct = 33;
    Arc::make_mut(&mut slot.synth_config)["amp"]["gainPct"] = json!(33);
    for (config, gain) in [
        (Arc::make_mut(&mut slot.fm_config), 34),
        (Arc::make_mut(&mut slot.pluck_config), 35),
        (Arc::make_mut(&mut slot.drum_config), 36),
    ] {
        config["amp"]["gainPct"] = json!(gain);
        config["filter"]["resonance"] = json!(77);
        config["filterEnv"]["decayMs"] = json!(999);
    }
    Arc::make_mut(&mut slot.synth_config)["filter"]["resonance"] = json!(77);
    slot.sample_gain_pct = 37;
    Arc::make_mut(&mut slot.sample_filter)["resonance"] = json!(77);
    Arc::make_mut(&mut slot.sample_amp_env)["releaseMs"] = json!(999);
    for (kind, id) in [
        (FactoryLoadKind::SynthPreset, "acid_bass"),
        (FactoryLoadKind::FmPreset, "bell"),
        (FactoryLoadKind::PluckPreset, "steel"),
        (FactoryLoadKind::DrumKit, "heavy"),
        (FactoryLoadKind::SampleKit, "sdbkit"),
    ] {
        runner
            .execute_confirmed_action(factory_load(kind, 0, id))
            .unwrap();
    }
    let slot = &runner.instruments[0];
    assert_eq!(slot.synth_gain_pct, 33);
    assert_eq!(slot.synth_config["amp"]["gainPct"], 33);
    assert_eq!(slot.fm_config["amp"]["gainPct"], 34);
    assert_eq!(slot.pluck_config["amp"]["gainPct"], 35);
    assert_eq!(slot.drum_config["amp"]["gainPct"], 36);
    assert_eq!(slot.sample_gain_pct, 37);
    for config in [
        &slot.synth_config,
        &slot.fm_config,
        &slot.pluck_config,
        &slot.drum_config,
    ] {
        let (resonance, decay) = (
            &config["filter"]["resonance"],
            &config["filterEnv"]["decayMs"],
        );
        assert!(resonance.is_number() && *resonance != 77, "{resonance}");
        assert!(decay.is_number() && *decay != 999, "{decay}");
    }
    let (resonance, release) = (
        &slot.sample_filter["resonance"],
        &slot.sample_amp_env["releaseMs"],
    );
    assert!(resonance.is_number() && *resonance != 77, "{resonance}");
    assert!(release.is_number() && *release != 999, "{release}");
}
