use super::*;
use crate::native_runner::modulation::audio::instrument_modulation_audio_command;
use crate::native_runner::modulation::target::{classify_key, TargetMode, TargetValueKind};

#[test]
fn instrument_scalar_target_matrix_excludes_fm_enums_and_structural_sample_controls() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.instruments[0].kind = InstrumentType::Fm;
    runner.menu.rebuild(runner.menu_config());
    let tone = runner.resolve_aux_auto_map("", Some("instruments.0.fm.index"), None);
    assert_eq!(
        tone.iter()
            .map(|slot| slot.as_ref().unwrap().turn.as_ref().unwrap().key.as_str())
            .collect::<Vec<_>>(),
        [
            "instruments.0.fm.index",
            "instruments.0.fm.ratio",
            "instruments.0.fm.filter.cutoffHz",
            "instruments.0.fm.filter.resonance",
            "instruments.0.fm.ratioFineCents",
            "instruments.0.fm.amp.gainPct"
        ]
    );
    let index_env =
        runner.resolve_aux_auto_map("", Some("instruments.0.fm.indexEnv.attackMs"), None);
    assert_eq!(
        index_env[0].as_ref().unwrap().turn.as_ref().unwrap().key,
        "instruments.0.fm.indexEnv.attackMs"
    );
    for field in [
        "fm.index",
        "fm.amp.gainPct",
        "fm.filter.cutoffHz",
        "fm.filter.resonance",
    ] {
        let key = format!("instruments.0.{field}");
        assert!(supported_param_binding_key(&key));
        assert_eq!(classify_key(&key).unwrap().0, TargetValueKind::Numeric);
        assert_eq!(classify_key(&key).unwrap().1, TargetMode::Numeric);
        assert!(crate::native_runner::is_live_link_lfo_target_for_picker(
            &key
        ));
    }
    for field in ["fm.ratio", "fm.filter.type"] {
        let key = format!("instruments.0.{field}");
        assert!(!supported_param_binding_key(&key));
        assert!(classify_key(&key).is_none());
    }
    for (field, lfo) in [
        ("sample.tuneSemis", false),
        ("sample.amp.gainPct", true),
        ("sample.amp.velocitySensitivityPct", false),
    ] {
        let key = format!("instruments.0.{field}");
        assert!(supported_param_binding_key(&key));
        assert_eq!(
            crate::native_runner::is_live_link_lfo_target_for_picker(&key),
            lfo,
            "{key}"
        );
        assert!(matches!(
            instrument_modulation_audio_command(0, field, &json!(75)),
            Some(RuntimeAudioCommand::SetSampleBankParam { .. })
        ));
    }
    for field in [
        "synth.osc1.levelPct",
        "synth.osc1.detuneCents",
        "synth.osc1.pulseWidthPct",
        "synth.osc2.levelPct",
        "synth.osc2.detuneCents",
        "synth.osc2.pulseWidthPct",
        "synth.amp.gainPct",
    ] {
        assert!(matches!(
            instrument_modulation_audio_command(0, field, &json!(50)),
            Some(RuntimeAudioCommand::SetSynthParam { .. })
        ));
    }
}

#[test]
fn fm_live_link_lfo_uses_scalar_endpoint_and_release_restores_base() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.instruments[0].kind = InstrumentType::Fm;
    runner.link_lfos[0].enabled = true;
    runner.link_lfos[0].target = Some(numeric_binding("instruments.0.fm.index", 0.0, 100.0));
    runner.link_lfos[0].phase_pulses = 3;
    runner.transport.transport = RuntimeTransportState::Playing;
    runner.recompose_lfo_audio(false).unwrap();
    let commands = runner.outbox.drain_audio_commands();
    assert!(commands.iter().all(|command| matches!(command, RuntimeAudioCommand::SetFmParam { instrument_slot: 0, path, .. } if path == "fm.index")), "{commands:?}");
    assert_eq!(commands.len(), 1);
    runner.link_lfos[0].enabled = false;
    runner.recompose_lfo_audio(false).unwrap();
    assert!(
        matches!(&runner.outbox.drain_audio_commands()[..], [RuntimeAudioCommand::SetFmParam { instrument_slot: 0, path, value: 50.0, .. }] if path == "fm.index")
    );
}

#[test]
fn sample_gain_modulation_reaches_the_engine_above_100_pct() {
    let sent = |field: &str, value: f64| match instrument_modulation_audio_command(
        0,
        field,
        &json!(value),
    ) {
        Some(RuntimeAudioCommand::SetSampleBankParam { value, .. }) => value,
        other => panic!("{field}: {other:?}"),
    };
    assert_eq!(sent("sample.amp.gainPct", 286.0), 286.0);
    assert_eq!(sent("sample.amp.gainPct", 400.0), 300.0);
    assert_eq!(sent("sample.amp.velocitySensitivityPct", 150.0), 100.0);

    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.instruments[0].kind = InstrumentType::Sampler;
    runner.instruments[0].sample_gain_pct = 286;
    runner.link_lfos[0].enabled = true;
    runner.link_lfos[0].target = Some(numeric_binding(
        "instruments.0.sample.amp.gainPct",
        0.0,
        300.0,
    ));
    runner.link_lfos[0].phase_pulses = 3;
    runner.transport.transport = RuntimeTransportState::Playing;
    runner.recompose_lfo_audio(false).unwrap();
    let commands = runner.outbox.drain_audio_commands();
    assert!(
        matches!(&commands[..], [RuntimeAudioCommand::SetSampleBankParam { instrument_slot: 0, path, value, .. }] if path == "sample.amp.gainPct" && *value > 100.0),
        "{commands:?}"
    );
    runner.link_lfos[0].enabled = false;
    runner.recompose_lfo_audio(false).unwrap();
    assert!(
        matches!(&runner.outbox.drain_audio_commands()[..], [RuntimeAudioCommand::SetSampleBankParam { instrument_slot: 0, path, value: 286.0, .. }] if path == "sample.amp.gainPct")
    );
}

#[test]
fn runner_only_sample_modulation_does_not_replace_audio_slot() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.instruments[0].kind = InstrumentType::Sampler;
    for (field, min, max) in [
        ("sample.baseVelocity", 1.0, 127.0),
        ("sample.velocityLevels.high", 1.0, 127.0),
        ("sample.velocityLevels.medium", 1.0, 127.0),
        ("sample.velocityLevels.low", 1.0, 127.0),
    ] {
        runner.layers[0].param_mods.x[0] =
            Some(numeric_binding(&format!("instruments.0.{field}"), min, max));
        runner.apply_runtime_modulation(
            &[platform_core::TileTriggerIntent {
                x: 7,
                y: 0,
                degree: 0,
                kind: platform_core::TileTriggerKind::Activate,
            }],
            0,
        );
        assert!(
            !runner
                .outbox
                .drain_audio_commands()
                .iter()
                .any(|command| matches!(
                    command,
                    RuntimeAudioCommand::SetInstrumentSlot { .. }
                        | RuntimeAudioCommand::SetAudioConfig { .. }
                )),
            "{field}"
        );
    }
    let mut slot_binding = numeric_binding("instruments.0.sample.selectedSlot", 1.0, 8.0);
    slot_binding.kind = "enum".into();
    slot_binding.options = (1..=8).map(|index| index.to_string()).collect();
    runner.layers[0].param_mods.x[0] = Some(slot_binding);
    runner.apply_runtime_modulation(
        &[platform_core::TileTriggerIntent {
            x: 7,
            y: 0,
            degree: 0,
            kind: platform_core::TileTriggerKind::Activate,
        }],
        0,
    );
    assert_eq!(runner.instruments[0].selected_sample_slot, 7);
    assert!(!runner
        .outbox
        .drain_audio_commands()
        .iter()
        .any(|command| matches!(
            command,
            RuntimeAudioCommand::SetInstrumentSlot { .. }
                | RuntimeAudioCommand::SetAudioConfig { .. }
        )));
}

#[test]
fn inert_sample_bindings_reject_new_actions_but_legacy_config_still_loads() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    let inert = [
        "sample.ampEnv.attackMs",
        "sample.ampEnv.decayMs",
        "sample.ampEnv.sustainPct",
        "sample.ampEnv.releaseMs",
        "sample.filterEnv.attackMs",
        "sample.filterEnv.decayMs",
        "sample.filterEnv.sustainPct",
        "sample.filterEnv.releaseMs",
        "sample.filter.type",
        "sample.filter.envAmountPct",
        "sample.filter.keyTrackingPct",
    ];
    for field in inert {
        let key = format!("instruments.0.{field}");
        let binding = crate::native_menu::NativeParamBindingSpec {
            key: key.clone(),
            label: Some(field.into()),
            kind: if field.ends_with(".type") {
                "enum"
            } else {
                "number"
            }
            .into(),
            min: Some(0),
            max: Some(100),
            step: Some(1),
            user_min: None,
            user_max: None,
            options: if field.ends_with(".type") {
                vec!["lowpass".into(), "highpass".into()]
            } else {
                vec![]
            },
            invert: false,
        };
        for target in [
            "aux:0:turn",
            "shiftAux:0:turn",
            "xy:x",
            "param:0:x:0",
            "linkLfos.0.target",
        ] {
            runner
                .execute_menu_action(NativeMenuAction::SetParamBinding {
                    target: target.into(),
                    binding: binding.clone(),
                })
                .unwrap();
            assert!(runner.aux_bindings[0].is_none(), "{target} {field}");
            assert!(runner.shift_aux_bindings[0].is_none(), "{target} {field}");
            assert!(runner.xy.x_binding.is_none(), "{target} {field}");
            assert!(
                runner.layers[0].param_mods.x[0].is_none(),
                "{target} {field}"
            );
            assert!(runner.link_lfos[0].target.is_none(), "{target} {field}");
        }
    }

    let legacy_key = "instruments.0.sample.ampEnv.attackMs";
    let mut legacy = runner.config_payload();
    legacy["runtimeConfig"]["instruments"][0]["type"] = json!("sampler");
    legacy["runtimeConfig"]["auxBindings"]["aux1"] =
        json!({ "turnKey": legacy_key, "pressAction": null });
    legacy["runtimeConfig"]["xy"]["x"] = json!({
        "key": legacy_key, "kind": "number", "min": 0, "max": 5000, "step": 5, "invert": false
    });
    runner.apply_config_payload(legacy).unwrap();
    assert_eq!(
        runner.aux_bindings[0].as_ref().unwrap().turn_key.as_deref(),
        Some(legacy_key)
    );
    assert_eq!(runner.xy.x_binding.as_ref().unwrap().key, legacy_key);
    runner.active_play_mode = ActivePlayMode::Page(PlayMode::Xy);
    runner.xy.smoothing_ms = 0;
    let _ = runner.messages_with_snapshot().unwrap();
    let messages = device_input(&mut runner, json!({ "type": "grid_press", "x": 7, "y": 0 }));
    assert!(!messages.iter().any(|message| matches!(message,
        RunnerMessage::AudioCommands { commands } if commands.iter().any(|command| matches!(command,
            RuntimeAudioCommand::SetInstrumentSlot { .. } | RuntimeAudioCommand::SetAudioConfig { .. }
        ))
    )));

    runner.menu.rebuild(runner.menu_config());
    assert!(runner
        .menu
        .focus_item_key("instruments.0.sample.ampEnv.attackMs"));
    device_input(&mut runner, json!({ "type": "button_fn", "pressed": true }));
    device_input(
        &mut runner,
        json!({ "type": "encoder_press", "id": "aux2" }),
    );
    assert!(runner.aux_bindings[1].is_none());
    assert_eq!(
        runner
            .display
            .toast
            .as_ref()
            .map(|toast| toast.message.as_str()),
        Some("That setting can't be mapped.")
    );
}

#[test]
fn every_offered_instrument_binding_loads_back_from_its_saved_payload() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    let mut checked = 0;
    for kind in ["synth", "fm", "pluck", "drum", "sampler", "midi"] {
        runner.instruments[0].kind = InstrumentType::from_wire_name(kind).unwrap();
        runner.menu.rebuild(runner.menu_config());
        let mut offered = Vec::new();
        offered_bindings(&runner.menu.browsable_root(), &mut offered);
        offered.retain(|binding| binding.key.starts_with("instruments.0."));
        for spec in offered {
            let binding = native_binding_from_spec(spec.clone());
            let loaded = param_binding_from_payload(&param_binding_payload(Some(&binding)));
            assert_eq!(
                loaded.map(|binding| binding.key),
                Some(spec.key.clone()),
                "{kind}"
            );
            checked += 1;
        }
    }
    assert!(checked > 60, "checked {checked}");
}
