use super::*;

fn instrument_runner(kind: &str) -> NativeRunner {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.instruments[0].kind = InstrumentType::from_wire_name(kind).unwrap();
    runner.rebuild_menu();
    runner.transport.transport = RuntimeTransportState::Playing;
    let _ = runner.messages_with_snapshot().unwrap();
    runner
}

fn focus(runner: &mut NativeRunner, key: &str) {
    assert!(runner.menu.focus_item_key(key), "{key}");
}

/// Expected turns in priority order: Aux 1-3, then Shift + Aux 1-3; the rest must be empty.
fn assert_map<const N: usize>(runner: &NativeRunner, expected: [Option<(&str, &str)>; N]) {
    let count = platform_core::AUX_ENCODER_COUNT;
    for index in 0..2 * count {
        let slot = if index < count {
            runner.effective_aux_slot(index)
        } else {
            runner.effective_shift_aux_slot(index - count)
        };
        assert_eq!(
            slot.turn
                .as_ref()
                .map(|turn| (turn.key.as_str(), turn.label.as_str())),
            expected.get(index).copied().flatten(),
            "slot {}",
            index + 1
        );
    }
}

fn turn(runner: &mut NativeRunner, id: &str) -> Vec<RuntimeAudioCommand> {
    device_input(
        runner,
        json!({ "type": "encoder_turn", "id": id, "delta": 1 }),
    )
    .iter()
    .flat_map(|message| match message {
        RunnerMessage::AudioCommands { commands } => commands.clone(),
        _ => Vec::new(),
    })
    .collect()
}

fn open_aux_map(runner: &mut NativeRunner) {
    runner.skip_startup_splash();
    for input in [
        json!({ "type": "button_fn", "pressed": true }),
        json!({ "type": "encoder_press", "id": "main" }),
        json!({ "type": "button_fn", "pressed": false }),
    ] {
        device_input(runner, input);
    }
}

fn assert_overlay(runner: &mut NativeRunner, title: &str, labels: [&str; 3]) {
    open_aux_map(runner);
    let snapshot = runner.snapshot().unwrap();
    assert_eq!(snapshot["display"]["title"], "AUX MAP");
    let popup = runner.display.help_popup.as_ref().unwrap();
    let lines = &popup.lines;
    assert_eq!(lines[0], format!("Auto: {title}"));
    for (index, label) in labels.into_iter().enumerate() {
        let encoder = index as u8 + 1;
        let at = popup
            .caps
            .iter()
            .position(|cap| {
                *cap == Some(crate::oled_frame::OledAuxCap {
                    encoder,
                    shift: false,
                })
            })
            .unwrap_or_else(|| panic!("Aux {encoder} cap in {lines:?}"));
        if label == "-" {
            assert_eq!(lines[at], "Trn -", "Aux {encoder}");
            continue;
        }
        let target = lines[at..]
            .iter()
            .take_while(|line| !line.starts_with("Clk "))
            .cloned()
            .collect::<Vec<_>>()
            .join(" ");
        for word in label.split_whitespace() {
            assert!(target.contains(word), "Aux {encoder} {word}: {target}");
        }
    }
    device_input(runner, json!({ "type": "button_a", "pressed": true }));
}

#[test]
fn fm_tone_auto_map_turns_index_without_replacing_any_slot() {
    let mut runner = instrument_runner("fm");
    let other = runner.instruments[1].clone();
    focus(&mut runner, "instruments.0.fm.ratio");
    assert_map(
        &runner,
        [
            Some(("instruments.0.fm.index", "Index")),
            Some(("instruments.0.fm.ratio", "Ratio")),
            Some(("instruments.0.fm.filter.cutoffHz", "Cutoff")),
            Some(("instruments.0.fm.filter.resonance", "Res")),
            Some(("instruments.0.fm.ratioFineCents", "Fine")),
            Some(("instruments.0.fm.amp.gainPct", "Gain")),
        ],
    );
    assert_overlay(&mut runner, "FM", ["Index", "Ratio", "Cutoff"]);
    device_input(&mut runner, json!({ "type": "button_fn", "pressed": true }));
    let commands = turn(&mut runner, "aux1");
    device_input(
        &mut runner,
        json!({ "type": "button_fn", "pressed": false }),
    );
    assert!(
        matches!(&commands[..], [RuntimeAudioCommand::SetVoiceParam {
        instrument_slot: 0, param, value: 51.0, ..
    }] if *param == voice_param("fm.index")),
        "{commands:?}"
    );
    assert_eq!(runner.instruments[1], other);
    focus(&mut runner, "instruments.0.fm.filter.cutoffHz");
    assert_map(
        &runner,
        [
            Some(("instruments.0.fm.filter.cutoffHz", "Cutoff")),
            Some(("instruments.0.fm.filter.resonance", "Res")),
            Some(("instruments.0.fm.filter.envAmountPct", "Env")),
            Some(("instruments.0.fm.filter.keyTrackingPct", "Key")),
            Some(("instruments.0.fm.filter.type", "Type")),
        ],
    );
    focus(&mut runner, "instruments.0.fm.amp.gainPct");
    assert_map(
        &runner,
        [
            Some(("instruments.0.fm.amp.gainPct", "Gain")),
            Some(("instruments.0.fm.amp.velocitySensitivityPct", "Vel")),
            None,
            None,
        ],
    );
}

#[test]
fn plucked_string_auto_map_turns_decay_without_replacing_any_slot() {
    let mut runner = instrument_runner("pluck");
    let other = runner.instruments[1].clone();
    focus(&mut runner, "instruments.0.pluck.decayMs");
    assert_map(
        &runner,
        [
            Some(("instruments.0.pluck.decayMs", "Dec")),
            Some(("instruments.0.pluck.brightnessPct", "Bright")),
            Some(("instruments.0.pluck.pickPositionPct", "Pick")),
            Some(("instruments.0.pluck.bodyAmountPct", "Body")),
            Some(("instruments.0.pluck.dispersionPct", "Disp")),
            Some(("instruments.0.pluck.amp.gainPct", "Gain")),
        ],
    );
    assert_overlay(&mut runner, "Pluck", ["Dec", "Bright", "Pick"]);
    device_input(&mut runner, json!({ "type": "button_fn", "pressed": true }));
    let commands = turn(&mut runner, "aux1");
    device_input(
        &mut runner,
        json!({ "type": "button_fn", "pressed": false }),
    );
    assert!(
        matches!(&commands[..], [RuntimeAudioCommand::SetVoiceParam {
        instrument_slot: 0, param, value: 1075.0, ..
    }] if *param == voice_param("pluck.decayMs")),
        "{commands:?}"
    );
    assert_eq!(runner.instruments[1], other);
    focus(&mut runner, "instruments.0.pluck.filter.cutoffHz");
    assert_map(
        &runner,
        [
            Some(("instruments.0.pluck.filter.cutoffHz", "Cutoff")),
            Some(("instruments.0.pluck.filter.resonance", "Res")),
            Some(("instruments.0.pluck.filter.envAmountPct", "Env")),
            Some(("instruments.0.pluck.filter.keyTrackingPct", "Key")),
            Some(("instruments.0.pluck.filter.type", "Type")),
        ],
    );
    focus(&mut runner, "instruments.0.pluck.amp.gainPct");
    assert_map(
        &runner,
        [
            Some(("instruments.0.pluck.amp.gainPct", "Gain")),
            Some(("instruments.0.pluck.amp.velocitySensitivityPct", "Vel")),
            None,
            None,
        ],
    );
}

#[test]
fn drum_velocity_rows_auto_map_base_levels_and_gain_like_the_sampler() {
    let mut runner = instrument_runner("drum");
    for key in [
        "instruments.0.drum.baseVelocity",
        "instruments.0.drum.velocityLevelsEnabled",
    ] {
        focus(&mut runner, key);
        assert_map(
            &runner,
            [
                Some(("instruments.0.drum.baseVelocity", "Base")),
                Some(("instruments.0.drum.velocityLevelsEnabled", "Levels")),
                Some(("instruments.0.drum.amp.gainPct", "Gain")),
            ],
        );
    }
}

#[test]
fn drum_voice_auto_map_follows_selected_voice_and_edits_only_its_tone() {
    let mut runner = instrument_runner("drum");
    let other = runner.instruments[1].clone();
    focus(&mut runner, "instruments.0.drum.voice");
    assert_map(
        &runner,
        [
            Some(("instruments.0.drum.voices.0.tuneSemis", "Tune")),
            Some(("instruments.0.drum.voices.0.decayMs", "Dec")),
            Some(("instruments.0.drum.voices.0.tonePct", "Tone")),
            Some(("instruments.0.drum.voices.0.levelPct", "Level")),
            Some(("instruments.0.drum.voices.0.noiseMixPct", "Noise")),
            Some(("instruments.0.drum.voices.0.attackMs", "Atk")),
        ],
    );
    runner.menu.state.editing = true;
    device_input(
        &mut runner,
        json!({ "type": "encoder_turn", "id": "main", "delta": 2 }),
    );
    assert_eq!(runner.drum_selected_voices[0], 2);
    let _ = runner.messages_with_snapshot().unwrap();
    focus(&mut runner, "instruments.0.drum.voice");
    let voice_two = [
        Some(("instruments.0.drum.voices.2.tuneSemis", "Tune")),
        Some(("instruments.0.drum.voices.2.decayMs", "Dec")),
        Some(("instruments.0.drum.voices.2.tonePct", "Tone")),
        Some(("instruments.0.drum.voices.2.levelPct", "Level")),
        Some(("instruments.0.drum.voices.2.noiseMixPct", "Noise")),
        Some(("instruments.0.drum.voices.2.attackMs", "Atk")),
    ];
    assert_map(&runner, voice_two);
    assert_overlay(&mut runner, "Drum", ["Tune", "Dec", "Tone"]);
    focus(&mut runner, "instruments.0.drum.voices.2.tonePct");
    assert_map(&runner, voice_two);
    let original = runner.instruments[0].drum_config["voices"][0].clone();
    let commands = turn(&mut runner, "aux3");
    assert!(
        matches!(&commands[..], [RuntimeAudioCommand::SetVoiceParam {
        instrument_slot: 0, param, ..
    }] if *param == voice_param("drum.voices.2.tonePct")),
        "{commands:?}"
    );
    assert_eq!(runner.instruments[0].drum_config["voices"][0], original);
    assert_eq!(runner.instruments[1], other);
    focus(&mut runner, "instruments.0.drum.filter.cutoffHz");
    assert_map(
        &runner,
        [
            Some(("instruments.0.drum.filter.cutoffHz", "Cutoff")),
            Some(("instruments.0.drum.filter.resonance", "Res")),
            Some(("instruments.0.drum.filter.envAmountPct", "Env")),
            Some(("instruments.0.drum.filter.keyTrackingPct", "Key")),
            Some(("instruments.0.drum.filter.type", "Type")),
        ],
    );
    focus(&mut runner, "instruments.0.drum.amp.gainPct");
    assert_map(
        &runner,
        [
            Some(("instruments.0.drum.amp.gainPct", "Gain")),
            Some(("instruments.0.drum.amp.velocitySensitivityPct", "Vel")),
            None,
            None,
        ],
    );
}

#[test]
fn sampler_auto_map_covers_filter_envelopes_and_amp_like_other_instruments() {
    let mut runner = instrument_runner("sampler");
    focus(&mut runner, "instruments.0.sample.filter.cutoffHz");
    assert_map(
        &runner,
        [
            Some(("instruments.0.sample.filter.cutoffHz", "Cutoff")),
            Some(("instruments.0.sample.filter.resonance", "Res")),
            Some(("instruments.0.sample.filter.envAmountPct", "Env")),
            Some(("instruments.0.sample.filter.keyTrackingPct", "Key")),
            Some(("instruments.0.sample.filter.type", "Type")),
        ],
    );
    assert_overlay(&mut runner, "Sample Filter", ["Cutoff", "Res", "Env"]);
    let fine_turn = |runner: &mut NativeRunner, id: &str| {
        device_input(runner, json!({ "type": "button_fn", "pressed": true }));
        let commands = turn(runner, id);
        device_input(runner, json!({ "type": "button_fn", "pressed": false }));
        commands
    };
    let commands = fine_turn(&mut runner, "aux3");
    assert!(
        matches!(&commands[..], [RuntimeAudioCommand::SetVoiceParam {
        instrument_slot: 0, param, value: 1.0, ..
    }] if *param == voice_param("sample.filter.envAmountPct")),
        "{commands:?}"
    );
    assert_eq!(runner.instruments[0].sample_filter["envAmountPct"], 1);
    focus(&mut runner, "instruments.0.sample.ampEnv.attackMs");
    let commands = fine_turn(&mut runner, "aux1");
    assert!(
        matches!(&commands[..], [RuntimeAudioCommand::SetVoiceParam {
        instrument_slot: 0, param, value: 1.0, ..
    }] if *param == voice_param("sample.ampEnv.attackMs")),
        "{commands:?}"
    );
    assert_eq!(runner.instruments[0].sample_amp_env["attackMs"], 1);
    for env in ["ampEnv", "filterEnv"] {
        focus(&mut runner, &format!("instruments.0.sample.{env}.attackMs"));
        let key = |field: &str| format!("instruments.0.sample.{env}.{field}");
        let (attack, decay, release, sustain) = (
            key("attackMs"),
            key("decayMs"),
            key("releaseMs"),
            key("sustainPct"),
        );
        assert_map(
            &runner,
            [
                Some((attack.as_str(), "Atk")),
                Some((decay.as_str(), "Dec")),
                Some((release.as_str(), "Rel")),
                Some((sustain.as_str(), "Sus")),
            ],
        );
    }
    focus(&mut runner, "instruments.0.sample.amp.gainPct");
    assert_map(
        &runner,
        [
            Some(("instruments.0.sample.amp.gainPct", "Gain")),
            Some(("instruments.0.sample.amp.velocitySensitivityPct", "Vel")),
        ],
    );
    focus(&mut runner, "instruments.0.sample.baseVelocity");
    assert_map(
        &runner,
        [
            Some(("instruments.0.sample.selectedSlot", "Slot")),
            Some(("instruments.0.sample.tuneSemis", "Tune")),
            Some(("instruments.0.sample.baseVelocity", "Base")),
            Some(("instruments.0.sample.velocityLevelsEnabled", "Levels")),
            Some(("instruments.0.sample.amp.gainPct", "Gain")),
        ],
    );
}

#[test]
fn the_aux_map_names_the_page_of_every_instrument_type_by_one_rule() {
    for (kind, key, title) in [
        ("synth", "synth.osc1.levelPct", "Osc 1"),
        ("synth", "synth.filter.cutoffHz", "Synth Filter"),
        ("synth", "synth.ampEnv.attackMs", "Amp Env"),
        ("synth", "synth.amp.gainPct", "Synth"),
        ("fm", "fm.index", "FM"),
        ("fm", "fm.indexEnv.attackMs", "Index Env"),
        ("fm", "fm.filter.cutoffHz", "FM Filter"),
        ("fm", "fm.filterEnv.attackMs", "Filter Env"),
        ("pluck", "pluck.brightnessPct", "Pluck"),
        ("pluck", "pluck.filter.cutoffHz", "Pluck Filter"),
        ("pluck", "pluck.ampEnv.releaseMs", "Amp Env"),
        ("drum", "drum.voices.0.tonePct", "Drum"),
        ("drum", "drum.filter.cutoffHz", "Drum Filter"),
        ("drum", "drum.filterEnv.attackMs", "Filter Env"),
        ("sampler", "sample.tuneSemis", "Sample"),
        ("sampler", "sample.filter.cutoffHz", "Sample Filter"),
        ("sampler", "sample.filterEnv.attackMs", "Filter Env"),
    ] {
        let mut runner = instrument_runner(kind);
        focus(&mut runner, &format!("instruments.0.{key}"));
        open_aux_map(&mut runner);
        let popup = runner.display.help_popup.as_ref().expect("the Aux Map");
        assert_eq!(popup.lines[0], format!("Auto: {title}"), "{key}");
    }
}
