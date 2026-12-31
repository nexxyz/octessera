use super::*;
use crate::native_runner::modulation::audio::instrument_modulation_audio_command;
use crate::native_runner::modulation::target::{classify_key, TargetMode, TargetValueKind};

#[test]
fn instrument_scalar_target_matrix_takes_fm_filter_type_as_a_choice() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.instruments[0].kind = InstrumentType::Fm;
    runner.rebuild_menu();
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
    let key = "instruments.0.fm.filter.type";
    assert!(supported_param_binding_key(key));
    assert_eq!(classify_key(key).unwrap().0, TargetValueKind::Enum);
    assert!(!crate::native_runner::is_live_link_lfo_target_for_picker(
        key
    ));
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
            Some(RuntimeAudioCommand::SetVoiceParam {
                param: VoiceParam::SampleBank(_),
                ..
            })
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
            Some(RuntimeAudioCommand::SetVoiceParam {
                param: VoiceParam::Synth(_),
                ..
            })
        ));
    }
}

#[test]
fn fm_live_link_lfo_uses_scalar_endpoint_and_release_restores_base() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.instruments[0].kind = InstrumentType::Fm;
    runner.link_lfos[0].enabled = true;
    runner.link_lfos[0].target = Some(numeric_binding("instruments.0.fm.index", 0, 100));
    runner.link_lfos[0].phase_pulses = 3;
    runner.transport.transport = RuntimeTransportState::Playing;
    runner.recompose_lfo_audio(false).unwrap();
    let commands = runner.outbox.drain_audio_commands();
    assert!(commands.iter().all(|command| matches!(command, RuntimeAudioCommand::SetVoiceParam { instrument_slot: 0, param, .. } if *param == voice_param("fm.index"))), "{commands:?}");
    assert_eq!(commands.len(), 1);
    runner.link_lfos[0].enabled = false;
    runner.recompose_lfo_audio(false).unwrap();
    assert!(
        matches!(&runner.outbox.drain_audio_commands()[..], [RuntimeAudioCommand::SetVoiceParam { instrument_slot: 0, param, value: 50.0, .. }] if *param == voice_param("fm.index"))
    );
}

#[test]
fn sample_gain_modulation_reaches_the_engine_above_100_pct() {
    let sent = |field: &str, value: f64| match instrument_modulation_audio_command(
        0,
        field,
        &json!(value),
    ) {
        Some(RuntimeAudioCommand::SetVoiceParam {
            value,
            param: VoiceParam::SampleBank(_),
            ..
        }) => value,
        other => panic!("{field}: {other:?}"),
    };
    assert_eq!(sent("sample.amp.gainPct", 286.0), 286.0);
    assert_eq!(sent("sample.amp.gainPct", 400.0), 300.0);
    assert_eq!(sent("sample.amp.velocitySensitivityPct", 150.0), 100.0);

    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.instruments[0].kind = InstrumentType::Sampler;
    runner.instruments[0].sample_gain_pct = 286;
    runner.link_lfos[0].enabled = true;
    runner.link_lfos[0].target = Some(numeric_binding("instruments.0.sample.amp.gainPct", 0, 300));
    runner.link_lfos[0].phase_pulses = 3;
    runner.transport.transport = RuntimeTransportState::Playing;
    runner.recompose_lfo_audio(false).unwrap();
    let commands = runner.outbox.drain_audio_commands();
    assert!(
        matches!(&commands[..], [RuntimeAudioCommand::SetVoiceParam { instrument_slot: 0, param, value, .. }] if *param == voice_param("sample.amp.gainPct") && *value > 100.0),
        "{commands:?}"
    );
    runner.link_lfos[0].enabled = false;
    runner.recompose_lfo_audio(false).unwrap();
    assert!(
        matches!(&runner.outbox.drain_audio_commands()[..], [RuntimeAudioCommand::SetVoiceParam { instrument_slot: 0, param, value: 286.0, .. }] if *param == voice_param("sample.amp.gainPct"))
    );
}

#[test]
fn runner_only_sample_modulation_does_not_replace_audio_slot() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.instruments[0].kind = InstrumentType::Sampler;
    for (field, min, max) in [
        ("sample.baseVelocity", 1, 127),
        ("sample.velocityLevels.high", 1, 127),
        ("sample.velocityLevels.medium", 1, 127),
        ("sample.velocityLevels.low", 1, 127),
    ] {
        runner.layers[0].param_mods.slots_mut(ModulationAxis::X)[0] =
            Some(numeric_binding(&format!("instruments.0.{field}"), min, max));
        runner.apply_runtime_modulation(
            &[platform_core::TileTriggerIntent {
                x: 7,
                y: 0,
                degree: 0,
                kind: platform_core::TileTriggerKind::Activate,
                intensity: platform_core::DEFAULT_TILE_INTENSITY,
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
    let mut slot_binding = numeric_binding("instruments.0.sample.selectedSlot", 1, 8);
    slot_binding.kind = "enum".into();
    slot_binding.options = (1..=8).map(|index| index.to_string()).collect();
    runner.layers[0].param_mods.slots_mut(ModulationAxis::X)[0] = Some(slot_binding);
    runner.apply_runtime_modulation(
        &[platform_core::TileTriggerIntent {
            x: 7,
            y: 0,
            degree: 0,
            kind: platform_core::TileTriggerKind::Activate,
            intensity: platform_core::DEFAULT_TILE_INTENSITY,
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

/// A Sample Slot modulation selects through the same path as the row: only on a Sampler, and
/// within its slots.
#[test]
fn a_sample_slot_modulation_selects_only_a_samplers_slots() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.instruments[0].kind = InstrumentType::Synth;
    runner.layers[0].param_mods.slots_mut(ModulationAxis::X)[0] =
        Some(numeric_binding("instruments.0.sample.selectedSlot", 1, 12));
    let press_column = |runner: &mut NativeRunner, x: usize| {
        runner.apply_runtime_modulation(
            &[platform_core::TileTriggerIntent {
                x,
                y: 0,
                degree: 0,
                kind: platform_core::TileTriggerKind::Activate,
                intensity: platform_core::DEFAULT_TILE_INTENSITY,
            }],
            0,
        );
    };
    press_column(&mut runner, 7);
    assert_eq!(runner.instruments[0].selected_sample_slot, 0);
    runner.instruments[0].kind = InstrumentType::Sampler;
    press_column(&mut runner, 6);
    assert_eq!(
        runner.instruments[0].selected_sample_slot,
        platform_core::SAMPLE_SLOT_COUNT - 1
    );
}

/// A Sample Slot binding that names no number leaves the slot as it is.
#[test]
fn a_sample_slot_binding_that_is_no_number_selects_nothing() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.instruments[0].kind = InstrumentType::Sampler;
    runner.instruments[0].selected_sample_slot = 2;
    for value in ["NaN", "inf", "-inf", "slot"] {
        assert!(!runner.apply_instrument_param_binding(
            0,
            "sample.selectedSlot",
            Value::String(value.into()),
        ));
        assert_eq!(runner.instruments[0].selected_sample_slot, 2, "{value}");
    }
}

#[test]
fn sampler_envelope_and_filter_shape_rows_take_every_binding_and_load_back_from_a_save() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.instruments[0].kind = InstrumentType::Sampler;
    runner.rebuild_menu();
    let fields = [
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
    for field in fields {
        let key = format!("instruments.0.{field}");
        let binding = crate::native_menu::NativeParamBinding {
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
        for target in ["aux:0:turn", "shiftAux:0:turn", "xy:x"] {
            runner
                .execute_menu_action(NativeMenuAction::SetParamBinding {
                    target: target.into(),
                    binding: binding.clone(),
                })
                .unwrap();
        }
        let aux = runner.aux_bindings[0].as_ref();
        assert_eq!(
            aux.and_then(|aux| aux.turn_key.as_deref()),
            Some(key.as_str())
        );
        let shift = runner.shift_aux_bindings[0].as_ref();
        assert_eq!(
            shift.and_then(|aux| aux.turn_key.as_deref()),
            Some(key.as_str())
        );
        assert_eq!(
            runner
                .xy
                .x_binding
                .as_ref()
                .map(|binding| binding.key.as_str()),
            Some(key.as_str())
        );

        let saved = runner.config_payload();
        let documents = split_system_patch_documents(&saved).unwrap();
        let stored = compose_system_patch_documents(&documents.system, &documents.patch).unwrap();
        let mut loaded = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
        loaded.apply_config_payload(stored).unwrap();
        assert_eq!(
            loaded
                .xy
                .x_binding
                .as_ref()
                .map(|binding| binding.key.as_str()),
            Some(key.as_str()),
            "a saved {field} mapping loads back"
        );
    }

    assert!(runner
        .menu
        .focus_item_key("instruments.0.sample.ampEnv.attackMs"));
    device_input(&mut runner, json!({ "type": "button_fn", "pressed": true }));
    device_input(
        &mut runner,
        json!({ "type": "encoder_press", "id": "aux2" }),
    );
    assert_eq!(
        runner.aux_bindings[1]
            .as_ref()
            .and_then(|aux| aux.turn_key.as_deref()),
        Some("instruments.0.sample.ampEnv.attackMs")
    );
}

#[test]
fn every_offered_instrument_binding_loads_back_from_its_saved_payload() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    let mut checked = 0;
    for kind in ["synth", "fm", "pluck", "drum", "sampler", "midi"] {
        runner.instruments[0].kind = InstrumentType::from_wire_name(kind).unwrap();
        runner.rebuild_menu();
        let mut offered = Vec::new();
        offered_bindings(&runner.menu.browsable_root(), &mut offered);
        offered.retain(|binding| binding.key.starts_with("instruments.0."));
        for spec in offered {
            let binding = stored_binding(spec.clone());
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

/// A mapping to another type's field moves nothing once the slot changed type: the old voice's
/// hidden config stays as it was and the patch stays clean.
#[test]
fn a_mapping_to_another_types_field_leaves_the_slot_alone() {
    for (kind, field, value) in [
        (InstrumentType::Pluck, "fm.filter.type", json!("highpass")),
        (InstrumentType::Pluck, "fm.ratio", json!("3")),
        (InstrumentType::Pluck, "fm.index", json!(3)),
        (
            InstrumentType::Synth,
            "pluck.filter.type",
            json!("highpass"),
        ),
        (InstrumentType::Synth, "drum.velocityLevels.high", json!(12)),
        (InstrumentType::Synth, "drum.voices.0.levelPct", json!(12)),
        (InstrumentType::Synth, "sample.followPitch", json!(false)),
        (InstrumentType::Synth, "sample.slots.0.startPct", json!(40)),
        (InstrumentType::Synth, "sample.baseVelocity", json!(12)),
        (InstrumentType::Fm, "synth.filter.cutoffHz", json!(200)),
        (InstrumentType::Fm, "synth.osc1.waveform", json!("square")),
    ] {
        let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
        runner.instruments[0].kind = kind;
        let before = runner.instruments[0].clone();
        let revision = runner.config_revision;
        let mut deltas = std::collections::BTreeMap::new();
        let key = format!("instruments.0.{field}");
        assert!(
            !runner.apply_param_binding_value(&key, value, &mut deltas),
            "{key} on {kind:?}"
        );
        assert!(runner.instruments[0] == before, "{key} on {kind:?}");
        assert_eq!(runner.config_revision, revision, "{key} on {kind:?}");
    }
}

/// A CC moved while its instrument is another type is not written, and lands the moment the
/// type changes back, not at some later full recomposition.
#[test]
fn a_held_cc_lands_when_its_instrument_returns_to_the_mapped_type() {
    use super::tempo_modulation::{map_cc, midi_runner, send_cc, set_menu_enum};
    let mut runner = midi_runner();
    map_cc(&mut runner, 0, "instruments.0.synth.amp.gainPct");
    set_menu_enum(&mut runner, "instruments.0.type", "fm");
    assert_eq!(runner.instruments[0].kind, InstrumentType::Fm);
    let before = runner.instruments[0].synth_gain_pct;

    send_cc(&mut runner, 1, 0);
    assert_eq!(runner.instruments[0].synth_gain_pct, before);

    set_menu_enum(&mut runner, "instruments.0.type", "synth");
    assert_eq!(runner.instruments[0].kind, InstrumentType::Synth);
    let landed = runner.instruments[0].synth_gain_pct;
    assert_ne!(landed, before);
    runner.toggle_bus_mute(0);
    assert_eq!(runner.instruments[0].synth_gain_pct, landed);
}

/// The same when a CC itself moves the slot's type.
#[test]
fn a_held_cc_lands_when_another_cc_returns_the_instrument_type() {
    use super::tempo_modulation::{map_cc, midi_runner, send_cc};
    let mut runner = midi_runner();
    map_cc(&mut runner, 0, "instruments.0.synth.amp.gainPct");
    map_cc(&mut runner, 1, "instruments.0.type");
    send_cc(&mut runner, 2, 127);
    assert_ne!(runner.instruments[0].kind, InstrumentType::Synth);
    let before = runner.instruments[0].synth_gain_pct;

    send_cc(&mut runner, 1, 0);
    assert_eq!(runner.instruments[0].synth_gain_pct, before);

    send_cc(&mut runner, 2, 18);
    assert_eq!(runner.instruments[0].kind, InstrumentType::Synth);
    let landed = runner.instruments[0].synth_gain_pct;
    assert_ne!(landed, before);
    runner.toggle_bus_mute(0);
    assert_eq!(runner.instruments[0].synth_gain_pct, landed);
}
