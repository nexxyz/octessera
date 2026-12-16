use super::*;
use crate::native_menu::PlatformAction;

fn commands(messages: &[RunnerMessage]) -> Vec<RuntimeAudioCommand> {
    messages
        .iter()
        .flat_map(|message| match message {
            RunnerMessage::AudioCommands { commands } => commands.clone(),
            _ => Vec::new(),
        })
        .collect()
}

fn drum_runner() -> NativeRunner {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    let mut payload = runner.config_payload();
    payload["runtimeConfig"]["instruments"][0]["type"] = json!("drum");
    runner.apply_config_payload(payload).unwrap();
    runner.rebuild_menu();
    let _ = runner.messages_with_snapshot().unwrap();
    runner
}

#[test]
fn sound_is_structural_but_kit_voice_and_common_numeric_edits_are_typed() {
    let mut runner = drum_runner();
    let revision = runner.audio_revisions.revision;
    let other = runner.instruments[1].clone();
    for (key, path, voice, delta) in [
        ("instruments.0.drum.voices.0.decayMs", "drum.decayMs", 0, 1),
        ("instruments.0.drum.voices.0.tonePct", "drum.tonePct", 0, 1),
        (
            "instruments.0.drum.voices.0.attackMs",
            "drum.attackMs",
            0,
            1,
        ),
        (
            "instruments.0.drum.voices.0.tuneSemis",
            "drum.tuneSemis",
            0,
            1,
        ),
        (
            "instruments.0.drum.voices.0.sweepSemis",
            "drum.sweepSemis",
            0,
            1,
        ),
        ("instruments.0.drum.voices.0.sweepMs", "drum.sweepMs", 0, 1),
        (
            "instruments.0.drum.voices.0.noiseMixPct",
            "drum.noiseMixPct",
            0,
            1,
        ),
        (
            "instruments.0.drum.voices.0.levelPct",
            "drum.levelPct",
            0,
            -1,
        ),
        ("instruments.0.drum.amp.gainPct", "drum.amp.gainPct", 0, 1),
        (
            "instruments.0.drum.filter.resonance",
            "drum.filter.resonance",
            0,
            1,
        ),
        (
            "instruments.0.drum.filterEnv.decayMs",
            "drum.filterEnv.decayMs",
            0,
            1,
        ),
    ] {
        assert!(runner.menu.focus_item_key(key), "{key}");
        runner.menu.state.editing = true;
        let edited = commands(&device_input(
            &mut runner,
            json!({ "type": "encoder_turn", "id": "main", "delta": delta }),
        ));
        assert!(
            matches!(&edited[..], [RuntimeAudioCommand::SetDrumParam {
            instrument_slot: 0, voice: actual_voice, path: actual_path, ..
        }] if *actual_voice == voice && actual_path == path),
            "{key}: {edited:?}"
        );
    }
    assert_eq!(runner.instruments[1], other);
    assert_eq!(runner.audio_revisions.revision, revision);

    let before = runner.instruments[0].drum_config["voices"][0].clone();
    assert!(runner
        .menu
        .focus_item_key("instruments.0.drum.voices.0.sound"));
    runner.menu.state.editing = true;
    let changed = commands(&device_input(
        &mut runner,
        json!({ "type": "encoder_turn", "id": "main", "delta": 1 }),
    ));
    assert!(
        matches!(&changed[..], [RuntimeAudioCommand::SetInstrumentSlot {
        instrument_slot: 0, config, ..
    }] if config["type"] == "drum" && config["drum"]["voices"][0]["sound"] == "snare"),
        "{changed:?}"
    );
    assert_ne!(runner.instruments[0].drum_config["voices"][0], before);
    assert_eq!(
        runner.instruments[0].drum_config["voices"][0],
        super::super::drum_config::drum_voice_default("snare").unwrap()
    );
    assert_eq!(runner.instruments[1], other);
}

#[test]
fn filter_env_edits_and_aux_turns_reach_the_kit_and_save() {
    let mut runner = drum_runner();
    assert_eq!(
        runner.instruments[0].drum_config["filterEnv"],
        json!({ "attackMs": 5, "decayMs": 120, "sustainPct": 70, "releaseMs": 180 })
    );
    assert!(runner
        .menu
        .focus_item_key("aux:0:turn.instruments.0.drum.filterEnv.attackMs"));
    device_input(
        &mut runner,
        json!({ "type": "encoder_press", "id": "main" }),
    );
    let aux = commands(&device_input(
        &mut runner,
        json!({ "type": "encoder_turn", "id": "aux1", "delta": 4 }),
    ));
    assert!(
        matches!(&aux[..], [RuntimeAudioCommand::SetDrumParam {
        instrument_slot: 0, voice: 0, path, value, ..
    }] if path == "drum.filterEnv.attackMs" && *value > 5.0),
        "{aux:?}"
    );
    let saved = runner.config_payload();
    assert_eq!(
        saved["runtimeConfig"]["instruments"][0]["drum"]["filterEnv"]["attackMs"],
        runner.instruments[0].drum_config["filterEnv"]["attackMs"]
    );
    assert_ne!(
        saved["runtimeConfig"]["instruments"][0]["drum"]["filterEnv"]["attackMs"],
        json!(5)
    );
}

#[test]
fn kit_vel_sens_adds_its_sources_like_every_other_vel_sens() {
    use super::super::modulation::target::TargetMode;
    use super::super::modulation::target_table::instrument_field_target;
    for field in [
        "drum.amp.velocitySensitivityPct",
        "synth.amp.velocitySensitivityPct",
        "fm.amp.velocitySensitivityPct",
        "sample.amp.velocitySensitivityPct",
        "drum.filterEnv.sustainPct",
    ] {
        assert!(
            matches!(
                instrument_field_target(field),
                Some((_, TargetMode::Numeric))
            ),
            "{field}"
        );
    }
    assert!(matches!(
        instrument_field_target("drum.filterEnv.attackMs"),
        Some((_, TargetMode::Discrete))
    ));
    assert!(matches!(
        instrument_field_target("drum.filter.cutoffHz"),
        Some((_, TargetMode::Numeric))
    ));
}

#[test]
fn aux_and_xy_next_hit_voice_targets_emit_only_voice_scoped_scalars() {
    let mut runner = drum_runner();
    runner.drum_selected_voices[0] = 2;
    runner.rebuild_menu();
    runner.transport.transport = RuntimeTransportState::Playing;
    assert!(!super::super::modulation::audio::is_live_link_lfo_target(
        "instruments.0.drum.voices.2.tonePct"
    ));
    let other = runner.instruments[1].clone();
    assert!(runner
        .menu
        .focus_item_key("aux:0:turn.instruments.0.drum.voices.2.tonePct"));
    device_input(
        &mut runner,
        json!({ "type": "encoder_press", "id": "main" }),
    );
    let aux = commands(&device_input(
        &mut runner,
        json!({ "type": "encoder_turn", "id": "aux1", "delta": -1 }),
    ));
    assert!(
        matches!(&aux[..], [RuntimeAudioCommand::SetDrumParam {
        instrument_slot: 0, voice: 2, path, ..
    }] if path == "drum.tonePct"),
        "{aux:?}"
    );
    assert_eq!(runner.instruments[1], other);

    runner.active_play_mode = ActivePlayMode::Page(PlayMode::Xy);
    runner.xy.smoothing_ms = 0;
    runner.rebuild_menu();
    assert!(runner
        .menu
        .focus_item_key("xy:x.instruments.0.drum.voices.2.decayMs"));
    device_input(
        &mut runner,
        json!({ "type": "encoder_press", "id": "main" }),
    );
    assert_eq!(
        runner.xy.x_binding.as_ref().unwrap().key,
        "instruments.0.drum.voices.2.decayMs"
    );
    let _ = runner.messages_with_snapshot().unwrap();
    let xy = commands(&device_input(
        &mut runner,
        json!({ "type": "grid_press", "x": 7, "y": 0 }),
    ));
    assert!(
        matches!(&xy[..], [RuntimeAudioCommand::SetDrumParam {
        instrument_slot: 0, voice: 2, path, ..
    }] if path == "drum.decayMs"),
        "{xy:?}"
    );
    assert_eq!(runner.instruments[1], other);
    let saved = runner.config_payload();
    assert_eq!(
        saved["runtimeConfig"]["instruments"][0]["drum"]["voices"][2]["decayMs"],
        runner.instruments[0].drum_config["voices"][2]["decayMs"]
    );
}

#[test]
fn preview_is_one_transient_hit_without_tile_offset_or_config_command() {
    let mut runner = drum_runner();
    Arc::make_mut(&mut runner.instruments[0].drum_config)["voices"][4]["tuneSemis"] = json!(-5);
    Arc::make_mut(&mut runner.instruments[0].drum_config)["assignments"] =
        json!([{ "x": 0, "y": 0, "voice": 4, "tuneSemis": 24 }]);
    let _ = runner.messages_with_snapshot().unwrap();
    runner
        .execute_menu_action(crate::native_menu::NativeMenuAction::PlatformEffect(
            PlatformAction::DrumPreview { slot: 0, voice: 4 },
        ))
        .unwrap();
    let preview = runner.messages_with_snapshot().unwrap();
    let hits = preview
        .iter()
        .flat_map(|message| match message {
            RunnerMessage::TileHits { hits } => hits.clone(),
            _ => Vec::new(),
        })
        .collect::<Vec<_>>();
    assert_eq!(
        hits,
        vec![crate::protocol::TileHit {
            instrument_slot: 0,
            voice: 4,
            tile: 0,
            pitch_cents: 0,
            velocity: 100,
            midi_note: 45,
        }]
    );
    assert!(commands(&preview).is_empty());
    assert!(!preview.iter().any(|message| matches!(
        message,
        RunnerMessage::MidiEvents { .. } | RunnerMessage::MusicalEvents { .. }
    )));
    assert_eq!(
        runner.instruments[0].drum_config["assignments"][0]["tuneSemis"],
        24
    );
    assert_eq!(
        runner.instruments[0].drum_config["voices"][4]["tuneSemis"],
        -5
    );
}

fn bind_and_turn_aux1(
    runner: &mut NativeRunner,
    key: &str,
    delta: i32,
) -> Vec<RuntimeAudioCommand> {
    runner.rebuild_menu();
    assert!(
        runner.menu.focus_item_key(&format!("aux:0:turn.{key}")),
        "{key} is offered"
    );
    device_input(runner, json!({ "type": "encoder_press", "id": "main" }));
    let _ = runner.messages_with_snapshot().unwrap();
    commands(&device_input(
        runner,
        json!({ "type": "encoder_turn", "id": "aux1", "delta": delta }),
    ))
}

#[test]
fn mapped_follow_and_voice_rows_change_the_kit_without_reloading_the_slot() {
    for (field, delta) in [
        ("drum.followTranspose", 1),
        ("drum.followPitch", 1),
        ("drum.voice", 2),
        ("drum.baseVelocity", -3),
        ("drum.velocityLevelsEnabled", -1),
    ] {
        let mut runner = drum_runner();
        let state = |runner: &NativeRunner| {
            let drum = &runner.instruments[0].drum_config;
            (
                [
                    "followTranspose",
                    "followPitch",
                    "baseVelocity",
                    "velocityLevelsEnabled",
                ]
                .map(|key| drum[key].clone()),
                runner.drum_selected_voices[0],
            )
        };
        let before = state(&runner);
        let sent = bind_and_turn_aux1(&mut runner, &format!("instruments.0.{field}"), delta);
        assert_ne!(before, state(&runner), "{field} moved");
        assert!(
            !sent
                .iter()
                .any(|command| matches!(command, RuntimeAudioCommand::SetInstrumentSlot { .. })),
            "{field}: {sent:?}"
        );
    }
}

#[test]
fn midi_drum_gate_channel_and_enabled_are_mappable_like_their_midi_inst_twins() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    let mut payload = runner.config_payload();
    payload["runtimeConfig"]["instruments"][0]["type"] = json!("midi_drum");
    runner.apply_config_payload(payload).unwrap();
    let _ = runner.messages_with_snapshot().unwrap();
    let before = runner.instruments[0].midi_drum.settings;
    bind_and_turn_aux1(&mut runner, "instruments.0.midiDrum.channel", -3);
    bind_and_turn_aux1(&mut runner, "instruments.0.midiDrum.gateMs", 5);
    bind_and_turn_aux1(&mut runner, "instruments.0.midiDrum.enabled", 1);
    let after = runner.instruments[0].midi_drum.settings;
    assert_ne!(after.channel, before.channel);
    assert_ne!(after.gate.ms, before.gate.ms);
    assert_ne!(after.enabled, before.enabled);
    for field in ["tileNote", "tileVelocity"] {
        assert!(!runner
            .menu
            .focus_item_key(&format!("aux:0:turn.instruments.0.midiDrum.{field}")));
    }
}
