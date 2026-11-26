use super::*;
use crate::native_menu::PlatformAction;

#[test]
pub(crate) fn factory_load_applies_native_factory_without_loading_user_default() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    let effect = runner
        .execute_confirmed_action(NativeMenuAction::PlatformEffect(
            PlatformAction::FactoryLoad,
        ))
        .unwrap();

    assert!(effect.is_none());
    assert!(runner
        .apply_due_menu_key(std::time::Instant::now() + std::time::Duration::from_secs(1))
        .unwrap());
    assert_eq!(runner.layers[0].behavior_id, "life");
    assert_eq!(runner.layers[1].behavior_id, "sequencer");
    assert_eq!(runner.layers[2].behavior_id, "looper");
    assert_eq!(runner.transport.layer_algorithm_step_pulses[1], 12);
    assert_eq!(runner.layers[1].link.scan_unit, "1/8");
    assert_eq!(runner.instruments[0].route, MixerRoute::FxBus(2));
    assert_eq!(runner.instruments[1].name, "Sampler");
    assert_eq!(
        runner.display.toast.as_ref().unwrap().message,
        "Factory loaded"
    );

    runner.layers[1].link.scan_mode = ScanMode::Scanning;
    runner.select_active_layer(1).unwrap();
    runner
        .send(HostMessage::DeviceInput {
            input: json!({ "type": "grid_press", "x": 0, "y": 0 }),
            request_snapshot: None,
        })
        .unwrap();
    runner.select_active_layer(0).unwrap();
    runner.test_set_midi_enabled(true);
    runner.send(HostMessage::MidiRealtimeStart).unwrap();

    let first = runner
        .send(HostMessage::TransportPulseStep {
            pulses: 6,
            source: SyncSource::Internal,
            at_ppqn_pulse: None,
            request_snapshot: Some(false),
        })
        .unwrap();

    let second = runner
        .send(HostMessage::TransportPulseStep {
            pulses: 6,
            source: SyncSource::Internal,
            at_ppqn_pulse: None,
            request_snapshot: Some(false),
        })
        .unwrap();
    let third = runner
        .send(HostMessage::TransportPulseStep {
            pulses: 6,
            source: SyncSource::Internal,
            at_ppqn_pulse: None,
            request_snapshot: Some(false),
        })
        .unwrap();
    let mut note_ons = musical_note_ons(&first);
    note_ons.extend(musical_note_ons(&second));
    assert!(note_ons.iter().any(|(channel, _)| *channel == 0));
    let mut hits = tile_hit_ons(&first);
    hits.extend(tile_hit_ons(&second));
    hits.extend(tile_hit_ons(&third));
    assert!(hits.iter().any(|(slot, _)| *slot == 1));
}

#[test]
pub(crate) fn clear_all_confirmation_cancel_is_noop() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.patch_store.current_preset_name = Some("keeper".into());
    runner
        .execute_menu_action(NativeMenuAction::PlatformEffect(
            PlatformAction::SystemClearAll,
        ))
        .unwrap();
    assert_eq!(
        runner.display.confirm_dialog.as_ref().unwrap().title,
        "Confirm Load Empty"
    );

    runner
        .send(HostMessage::DeviceInput {
            input: json!({ "type": "encoder_press", "id": "main" }),
            request_snapshot: None,
        })
        .unwrap();

    assert_eq!(
        runner.patch_store.current_preset_name.as_deref(),
        Some("keeper")
    );
    assert_eq!(runner.layers[0].behavior_id, "life");
    assert_eq!(runner.audio_revisions.revision, 0);
}

#[test]
pub(crate) fn clear_all_confirm_stops_and_resets_patch_state() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.patch_store.current_preset_name = Some("old".into());
    runner.patch_store.preset_rename_source = Some("old".into());
    runner.patch_store.preset_draft_name = "custom draft".into();
    runner.patch_store.preset_names = vec!["old".into()];
    runner.instruments[0].kind = InstrumentType::Synth;
    runner.fx_buses[0].slots[0].fx_type = "delay".into();
    runner.grid_assign = Some(GridAssign::PlayFx(Default::default()));
    runner.aux_auto_map_enabled = false;
    runner.display.ui.ghost_tiles = false;
    runner.display.ui.master_volume = 77;
    runner.test_set_midi_enabled(true);
    runner.transport.transport = RuntimeTransportState::Playing;
    runner.shift_aux_bindings[0] = Some(NativeAuxBinding {
        turn_key: Some("masterVolume".into()),
        press_action: None,
    });

    runner
        .execute_confirmed_action(NativeMenuAction::PlatformEffect(
            PlatformAction::SystemClearAll,
        ))
        .unwrap();

    assert_eq!(runner.transport.transport, RuntimeTransportState::Stopped);
    assert!(runner
        .outbox
        .drain_platform_effects()
        .iter()
        .any(|effect| matches!(effect, RuntimePlatformEffect::MidiPanic)));
    assert!(runner
        .layers
        .iter()
        .all(|layer| layer.behavior_id == "none"));
    assert!(runner
        .layers
        .iter()
        .all(|layer| layer.behavior_config.is_null()));
    assert!(runner.config_payload()["runtimeConfig"]["layers"]
        .as_array()
        .unwrap()
        .iter()
        .all(|layer| layer["build"].get("savedState").is_none()));
    assert!(runner
        .instruments
        .iter()
        .all(|instrument| instrument.kind == InstrumentType::None));
    assert!(runner
        .fx_buses
        .iter()
        .all(|bus| bus.slots[0].fx_type == "none" && bus.slots[1].fx_type == "none"));
    assert!(runner.global_fx_slots.iter().all(|slot| slot == "none"));
    assert_eq!(runner.grid_assign, None);
    assert!(runner.shift_aux_bindings.iter().all(Option::is_none));
    assert!(runner
        .layers
        .iter()
        .flat_map(|layer| &layer.trigger_probability_map)
        .all(|mode| *mode == TileProbability::Full));
    assert_eq!(runner.patch_store.current_preset_name, None);
    assert_eq!(runner.patch_store.preset_rename_source, None);
    assert_ne!(runner.patch_store.preset_draft_name, "custom draft");
    assert_eq!(runner.patch_store.preset_names, vec!["old"]);
    assert!(!runner.aux_auto_map_enabled);
    assert!(!runner.display.ui.ghost_tiles);
    assert_eq!(runner.display.ui.master_volume, 77);
    assert!(runner.midi.enabled);
    assert_eq!(runner.audio_revisions.revision, 1);
    assert_eq!(
        runner.menu.value_for_key("instruments.0.type").as_deref(),
        Some("none")
    );
    assert_eq!(
        runner
            .menu
            .value_for_key("mixer.buses.0.slot1.type")
            .as_deref(),
        Some("none")
    );
    assert_eq!(
        runner.display.toast.as_ref().unwrap().message,
        "Cleared all"
    );
    let messages = runner.messages_with_snapshot().unwrap();
    assert!(messages.iter().any(|message| matches!(
        message,
        RunnerMessage::AudioCommands { commands }
            if commands.iter().any(|command| matches!(
                command,
                RuntimeAudioCommand::SetAudioConfig { revision: 1, config, .. }
                    if config["instruments"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .all(|instrument| instrument["type"] == "none")
                    && config["mixer"]["buses"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .all(|bus| bus["slot1"]["type"] == "none" && bus["slot2"]["type"] == "none")
            ))
    )));
}

#[test]
pub(crate) fn external_midi_realtime_respects_clock_in_and_start_stop_settings() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.test_set_midi_enabled(true);
    runner.transport.sync_source = SyncSource::External;

    runner.send(HostMessage::MidiRealtimeStart).unwrap();
    assert_eq!(runner.transport.transport, RuntimeTransportState::Stopped);
    runner.midi.clock_in_enabled = true;
    runner.midi.respond_to_start_stop = false;
    runner.send(HostMessage::MidiRealtimeStart).unwrap();
    assert_eq!(runner.transport.transport, RuntimeTransportState::Stopped);

    runner.midi.respond_to_start_stop = true;
    runner.send(HostMessage::MidiRealtimeStart).unwrap();
    assert_eq!(runner.transport.transport, RuntimeTransportState::Playing);
    runner.midi.clock_in_enabled = false;
    runner.send(HostMessage::MidiRealtimeStop).unwrap();
    assert_eq!(runner.transport.transport, RuntimeTransportState::Playing);
}

#[test]
pub(crate) fn midi_active_gates_inbound_realtime_transport_messages() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.transport.sync_source = SyncSource::External;
    runner.midi.clock_in_enabled = true;
    runner.midi.respond_to_start_stop = true;

    runner.send(HostMessage::MidiRealtimeStart).unwrap();
    assert_eq!(runner.transport.transport, RuntimeTransportState::Stopped);

    runner.transport.transport = RuntimeTransportState::Playing;
    runner.transport.current_ppqn_pulse = 10;
    runner
        .send(HostMessage::MidiRealtimeClock { pulses: 4 })
        .unwrap();
    runner.send(HostMessage::MidiRealtimeStop).unwrap();
    assert_eq!(runner.transport.current_ppqn_pulse, 10);
    assert_eq!(runner.transport.transport, RuntimeTransportState::Playing);
}

#[test]
pub(crate) fn switching_behavior_preserves_previous_behavior_config() {
    let mut runner = NativeRunner::new(NativeRunnerConfig {
        behavior_id: "life".into(),
        behavior_config: json!({ "randomCellsPerTick": 5, "randomTickInterval": 3 }),
        ..NativeRunnerConfig::default()
    })
    .unwrap();

    select_behavior(&mut runner, "keys");

    assert_eq!(runner.active_behavior().id(), "keys");
    assert_eq!(runner.active_behavior().id(), "keys");

    select_behavior(&mut runner, "life");
    assert_eq!(runner.active_behavior().id(), "life");
    assert_eq!(runner.active_behavior().id(), "life");
    assert_eq!(
        runner.active_layer().behavior_config["randomCellsPerTick"],
        5
    );
    assert_eq!(
        runner.active_layer().behavior_config["randomTickInterval"],
        3
    );
}

#[test]
pub(crate) fn sequencer_scanned_sampler_assignment_triggers_assigned_sample_slot() {
    let mut runner = NativeRunner::new(NativeRunnerConfig {
        behavior_id: "sequencer".into(),
        ..NativeRunnerConfig::default()
    })
    .unwrap();
    runner.instruments[0].kind = InstrumentType::Sampler;
    runner.instruments[0].sample_assignments = vec![NativeSampleAssignment {
        x: 0,
        y: 0,
        sample_slot: 2,
        level: None,
        tune_semis: 0,
        tune_cents: 0,
    }];
    runner.layers[0].link.scan_mode = ScanMode::Scanning;
    runner.layers[0].link.scan_axis = ScanAxis::Rows;
    runner.layers[0].link.scan_unit = "1/16".into();
    runner.layers[0].link.activate_slot = 0;
    runner.layers[0].link.stable_slot = 0;
    scan_every_lit_step(&mut runner.layers[0].link);
    runner.refresh_active_mapping_config();
    runner.refresh_active_interpretation_profile();

    runner
        .send(HostMessage::DeviceInput {
            input: json!({ "type": "grid_press", "x": 0, "y": 0 }),
            request_snapshot: None,
        })
        .unwrap();
    runner.transport.transport = RuntimeTransportState::Playing;
    let messages = runner
        .send(HostMessage::TransportPulseStep {
            pulses: 6,
            source: SyncSource::Internal,
            at_ppqn_pulse: None,
            request_snapshot: Some(false),
        })
        .unwrap();

    assert!(tile_hit_ons(&messages).contains(&(0, 2)));
}

#[test]
pub(crate) fn deferred_autosave_payload_restores_active_sequencer_grid_on_startup() {
    let mut runner = NativeRunner::new(NativeRunnerConfig {
        behavior_id: "sequencer".into(),
        ..NativeRunnerConfig::default()
    })
    .unwrap();
    runner.auto_save_default = true;

    let messages = runner
        .send(HostMessage::DeviceInput {
            input: json!({ "type": "grid_press", "x": 2, "y": 3 }),
            request_snapshot: None,
        })
        .unwrap();
    let payload = messages
        .iter()
        .find_map(|message| match message {
            RunnerMessage::PlatformEffects { effects } => {
                effects.iter().find_map(|effect| match effect {
                    RuntimePlatformEffect::StoreSaveDefault {
                        payload,
                        mode: Some(crate::DefaultSaveMode::Deferred),
                    } => Some(payload.clone()),
                    _ => None,
                })
            }
            _ => None,
        })
        .expect("deferred save payload");

    let mut restored = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    restored
        .send(HostMessage::RuntimeResult {
            result: RuntimeStoreResult::LoadDefaultResult {
                payload: Some(payload),
            },
        })
        .unwrap();

    assert_eq!(restored.active_behavior().id(), "sequencer");
    assert!(restored.active_engine().model().unwrap().tiles[platform_core::grid_index(2, 3)]);
}
