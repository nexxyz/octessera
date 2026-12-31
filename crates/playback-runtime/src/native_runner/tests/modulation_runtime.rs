use super::*;

fn ranged_volume_binding(min: i32, max: i32) -> NativeParamBinding {
    NativeParamBinding {
        user_min: Some(min),
        user_max: Some(max),
        ..volume_binding()
    }
}

fn pan_binding() -> NativeParamBinding {
    number_binding("instruments.0.mixer.pan", "Pan", 0, 32, 1)
}

#[test]
pub(crate) fn global_lfos_sum_shared_instrument_mixer_target_once() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.instruments[0].volume = 50;
    for (index, phase) in [(0, 24), (1, 72)] {
        runner.link_lfos[index].enabled = true;
        runner.link_lfos[index].phase_pulses = phase;
        runner.link_lfos[index].target = Some(volume_binding());
    }
    runner.transport.transport = RuntimeTransportState::Playing;

    let messages = internal_pulses(&mut runner, 1);
    let commands = audio_commands(&messages);
    let mixer = commands
        .iter()
        .find_map(|command| match command {
            RuntimeAudioCommand::SetInstrumentMixer {
                instrument_slot: 0,
                volume_pct,
                pan_pos,
                ..
            } => Some((*volume_pct, *pan_pos)),
            _ => None,
        })
        .expect("shared LFO target command");
    assert_eq!(mixer.0, Some(50.0));
    assert_eq!(
        commands
            .iter()
            .filter(|command| matches!(
                command,
                RuntimeAudioCommand::SetInstrumentMixer {
                    instrument_slot: 0,
                    ..
                }
            ))
            .count(),
        1
    );
}

#[test]
pub(crate) fn menu_edit_drops_a_held_xy_source_and_the_edit_is_what_plays() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.instruments[0].volume = 30;
    runner.xy.touch = NativeXyTouch {
        x: 0.5,
        y: 0.5,
        display_x: 0.5,
        display_y: 0.5,
        active: true,
    };
    runner.xy.x_binding = Some(volume_binding());
    runner.refresh_xy_runtime_sources();
    runner.process_modulation_step(false).unwrap();
    assert_eq!(runner.instruments[0].volume, 50);

    assert!(runner
        .menu
        .set_number_value_for_key("instruments.0.mixer.volume", 40));
    runner
        .apply_or_schedule_menu_key("instruments.0.mixer.volume")
        .unwrap();
    assert_eq!(runner.instruments[0].volume, 40);
    assert!(!runner
        .modulation_process
        .has_source(crate::native_runner::modulation::source::ModulationSourceId::play_x()));

    runner.set_param_binding_target("xy:x", None);
    assert_eq!(runner.instruments[0].volume, 40);
}

#[test]
pub(crate) fn the_held_source_touched_last_owns_the_key() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.instruments[0].volume = 50;
    let source_a = crate::native_runner::modulation::source::ModulationSourceId::layer_axis(
        0,
        crate::native_runner::modulation::source::ModulationAxis::X,
        0,
    )
    .unwrap();
    let source_b = crate::native_runner::modulation::source::ModulationSourceId::layer_axis(
        0,
        crate::native_runner::modulation::source::ModulationAxis::X,
        1,
    )
    .unwrap();

    runner.set_runtime_source_input(source_a, volume_binding(), 0.5);
    runner.set_runtime_source_input(source_b, volume_binding(), 0.25);
    runner.process_dirty_modulation_step(false).unwrap();
    assert_eq!(runner.instruments[0].volume, 25);
    let _ = runner.outbox.drain_audio_commands();

    assert!(!runner.modulation_process.has_source(source_a));

    runner.set_runtime_source_input(source_a, volume_binding(), 1.0);
    runner.process_dirty_modulation_step(false).unwrap();
    assert_eq!(runner.instruments[0].volume, 100);
    assert!(!runner.modulation_process.has_source(source_b));
}

#[test]
pub(crate) fn multi_target_grid_modulation_aggregates_revision_and_deferred_autosave() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.select_layer_behavior(1, "brain").unwrap();
    runner.auto_save_default = true;
    runner.config_revision = 0;
    runner.dirty_revision = None;
    runner.fast_autosave_marks = 0;
    runner.layer_behavior_rebuilds = 0;
    runner.behavior_state_serialization_calls.set(0);
    runner.pending.pending_autosave_payload_due_at = None;
    runner.layers[0].param_mods.slots_mut(ModulationAxis::X)[0] = Some(volume_binding());
    runner.layers[0].param_mods.slots_mut(ModulationAxis::X)[1] = Some(pan_binding());
    runner.layers[0].param_mods.slots_mut(ModulationAxis::Y)[0] = Some(number_binding(
        "layers.1.build.brain.randomSeedCells",
        "Seed Tiles",
        0,
        20,
        1,
    ));

    runner.apply_runtime_modulation(
        &[platform_core::TileTriggerIntent {
            x: 7,
            y: 7,
            degree: 0,
            kind: platform_core::TileTriggerKind::Activate,
            intensity: platform_core::DEFAULT_TILE_INTENSITY,
        }],
        0,
    );

    assert_eq!(runner.config_revision, 1);
    assert_eq!(runner.fast_autosave_marks, 1);
    assert_eq!(runner.layer_behavior_rebuilds, 0);
    assert_eq!(runner.behavior_state_serialization_calls.get(), 0);
    assert_eq!(runner.layers[1].behavior_config["randomSeedCells"], 20);
    assert_eq!(
        runner.layers[1].engine.serialized_state().unwrap()["randomSeedCells"],
        20
    );
    assert!(runner.pending.pending_autosave_payload_due_at.is_some());
    assert!(runner.pending.pending_save_revision.is_none());

    runner.make_deferred_work_due_now();
    let messages = runner.flush_deferred_menu_apply().unwrap();
    assert_eq!(
        messages
            .iter()
            .filter(|message| matches!(
                message,
                RunnerMessage::PlatformEffects { effects }
                    if effects.iter().any(|effect| matches!(
                        effect,
                        RuntimePlatformEffect::StoreSaveDefault { .. }
                    ))
            ))
            .count(),
        1
    );
}

#[test]
pub(crate) fn lfo_ranges_only_scale_deltas_and_canonical_clamp_is_order_independent() {
    for ranges in [[(0, 100), (20, 40)], [(20, 40), (0, 100)]] {
        let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
        runner.instruments[0].volume = 50;
        for (index, (min, max)) in ranges.into_iter().enumerate() {
            runner.link_lfos[index].enabled = true;
            runner.link_lfos[index].phase_pulses = 24;
            runner.link_lfos[index].depth_pct = 100;
            runner.link_lfos[index].target = Some(ranged_volume_binding(min, max));
        }
        runner.transport.transport = RuntimeTransportState::Playing;

        runner.recompose_lfo_audio(false).unwrap();
        let commands = runner.outbox.drain_audio_commands();
        assert!(commands.iter().any(|command| matches!(
            command,
            RuntimeAudioCommand::SetInstrumentMixer {
                instrument_slot: 0,
                volume_pct: Some(100.0),
                ..
            }
        )));
    }
}

#[test]
pub(crate) fn velocity_shape_and_note_behavior_modulation_syncs_engine_once() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.layers[0].param_mods.slots_mut(ModulationAxis::X)[0] = Some(NativeParamBinding {
        key: "instruments.0.noteBehavior".into(),
        label: Some("Note Behavior".into()),
        kind: "enum".into(),
        min: None,
        max: None,
        step: None,
        user_min: None,
        user_max: None,
        options: vec!["oneshot".into(), "hold".into()],
        invert: false,
    });
    runner.layers[0].param_mods.slots_mut(ModulationAxis::X)[1] = Some(number_binding(
        "instruments.0.velocityScalePct",
        "Vel Scale",
        0,
        2000,
        10,
    ));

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

    assert_eq!(runner.instruments[0].note_behavior, NoteBehavior::Hold);
    assert_eq!(runner.instruments[0].velocity_shape.scale_pct, 200);
}

#[test]
pub(crate) fn mapped_note_behavior_change_resends_the_sampler_slot_both_ways() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.instruments[0].kind = InstrumentType::Sampler;
    runner.instruments[0].note_behavior = NoteBehavior::Oneshot;
    runner.layers[0].param_mods.slots_mut(ModulationAxis::X)[0] = Some(NativeParamBinding {
        key: "instruments.0.noteBehavior".into(),
        label: Some("Note Behavior".into()),
        kind: "enum".into(),
        min: None,
        max: None,
        step: None,
        user_min: None,
        user_max: None,
        options: vec!["oneshot".into(), "hold".into()],
        invert: false,
    });
    for (x, behavior) in [(7, "hold"), (0, "oneshot")] {
        runner.outbox.drain_audio_commands();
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
        let resent: Vec<_> = runner
            .outbox
            .drain_audio_commands()
            .into_iter()
            .filter_map(|command| match command {
                RuntimeAudioCommand::SetInstrumentSlot {
                    instrument_slot: 0,
                    config,
                    ..
                } => Some(config["noteBehavior"].clone()),
                _ => None,
            })
            .collect();
        assert_eq!(resent, vec![json!(behavior)], "x={x}");
    }
}

#[test]
pub(crate) fn unchanged_ppqn_without_lfo_does_not_run_modulation_process() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.transport.transport = RuntimeTransportState::Playing;
    runner.modulation_process_calls = 0;

    internal_pulses(&mut runner, 24);

    assert_eq!(runner.modulation_process_calls, 0);
}

#[test]
pub(crate) fn active_link_modulation_refreshes_mapping_before_next_event() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.layers[0].param_mods.slots_mut(ModulationAxis::X)[0] = Some(number_binding(
        "layers.0.link.pitch.xSteps",
        "X Steps",
        -16,
        16,
        1,
    ));
    runner.layer_link_refreshes = 0;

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

    assert_eq!(runner.layers[0].link.x_steps, 16);
    assert_eq!(
        runner.active_engine().mapping_config().column_step_degrees,
        16
    );
    assert_eq!(runner.layer_link_refreshes, 1);
}

#[test]
pub(crate) fn lfo_pause_holds_stop_restores_and_base_edit_recomposes() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    let _ = runner.messages_with_snapshot().unwrap();
    runner.instruments[0].volume = 50;
    runner.link_lfos[0].enabled = true;
    runner.link_lfos[0].phase_pulses = 24;
    runner.link_lfos[0].target = Some(volume_binding());
    runner.transport.transport = RuntimeTransportState::Playing;
    let _ = internal_pulses(&mut runner, 1);
    let phase = runner.link_lfos[0].phase_pulses;

    runner.transport.transport = RuntimeTransportState::Paused;
    let paused = internal_pulses(&mut runner, 12);
    assert_eq!(runner.link_lfos[0].phase_pulses, phase);
    assert!(!audio_commands(&paused)
        .iter()
        .any(|command| matches!(command, RuntimeAudioCommand::SetInstrumentMixer { .. })));

    runner.transport.transport = RuntimeTransportState::Stopped;
    runner.reset_transport_position();
    let restored = device_input(
        &mut runner,
        json!({ "type": "encoder_turn", "delta": 0, "id": "main" }),
    );
    assert!(audio_commands(&restored).iter().any(|command| matches!(
        command,
        RuntimeAudioCommand::SetInstrumentMixer {
            instrument_slot: 0,
            volume_pct: Some(50.0),
            ..
        }
    )));

    runner.link_lfos[0].enabled = true;
    runner.link_lfos[0].phase_pulses = 0;
    runner.transport.transport = RuntimeTransportState::Playing;
    runner.recompose_lfo_audio(false).unwrap();
    assert!(runner.transient_lfo_overlay_for_key("instruments.0.mixer.volume"));
    assert!(runner
        .menu
        .set_number_value_for_key("instruments.0.mixer.volume", 40));
    runner
        .apply_or_schedule_menu_key("instruments.0.mixer.volume")
        .unwrap();
    assert_eq!(runner.instruments[0].volume, 40);
    assert!(runner.transient_lfo_overlay_for_key("instruments.0.mixer.volume"));
    let base_edit = device_input(
        &mut runner,
        json!({ "type": "encoder_turn", "delta": 0, "id": "main" }),
    );
    assert!(audio_commands(&base_edit).iter().any(|command| matches!(
        command,
        RuntimeAudioCommand::SetInstrumentMixer {
            instrument_slot: 0,
            volume_pct: Some(value),
            ..
        } if (value - 40.0).abs() < 0.01
    )));
}

#[test]
pub(crate) fn full_audio_replay_reapplies_lfo_overlay_and_failed_config_preserves_it() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.instruments[0].volume = 50;
    runner.link_lfos[0].enabled = true;
    runner.link_lfos[0].phase_pulses = 24;
    runner.link_lfos[0].target = Some(volume_binding());
    runner.transport.transport = RuntimeTransportState::Playing;
    let _ = runner.recompose_lfo_audio(false);
    runner.audio_revisions.revision += 1;
    runner.audio_revisions.last_snapshot = None;
    runner.queue_audio_config_if_changed();
    let replay = device_input(
        &mut runner,
        json!({ "type": "encoder_turn", "delta": 0, "id": "main" }),
    );
    let replay_commands = audio_commands(&replay);
    assert!(matches!(
        replay_commands.first(),
        Some(RuntimeAudioCommand::SetAudioConfig { .. })
    ));
    assert!(replay_commands.iter().any(|command| matches!(
        command,
        RuntimeAudioCommand::SetInstrumentMixer {
            instrument_slot: 0,
            ..
        }
    )));

    let before = runner.config_payload();
    let mut invalid = before.clone();
    invalid["runtimeConfig"]["linkLfos"] = json!([]);
    assert!(runner.apply_config_payload(invalid).is_err());
    assert_eq!(runner.config_payload(), before);
    assert!(runner.transient_lfo_overlay_for_key("instruments.0.mixer.volume"));
}
