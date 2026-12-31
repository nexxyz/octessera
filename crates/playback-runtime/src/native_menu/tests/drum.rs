use super::*;
use crate::native_menu::binding_picker::keep_numeric_binding_item;

fn drum_menu() -> NativeMenuModel {
    let instruments = [instrument(InstrumentType::Drum)];
    let mut cfg = config();
    cfg.instruments = &instruments;
    NativeMenuModel::new(cfg)
}

#[test]
fn drum_type_hides_note_mode_and_lists_drum_rows() {
    let mut menu = drum_menu();
    assert!(menu.focus_item_key("instruments.0.type"));
    assert!(
        matches!(&menu.current_item().value, NativeMenuValue::Enum { options, selected }
        if options == &["none", "synth", "sampler", "midi", "fm", "pluck", "drum", "midi_drum"] && options[*selected] == "drum")
    );
    assert!(menu
        .snapshot()
        .lines
        .iter()
        .any(|line| line == "  Type Drum"));
    let slot = &menu.root.children[2].children[0];
    assert_eq!(slot.label, "I1: Drum direct");
    assert_eq!(
        slot.children
            .iter()
            .map(|row| row.label.as_str())
            .collect::<Vec<_>>(),
        [
            "Type",
            "Note Off",
            "Drum",
            "Mixer",
            "Signal",
            "Bend Range",
            "Bend",
            "Vibrato",
            "Max Voices",
            "Auto Label",
            "Name",
            "Slot Actions"
        ]
    );
    let drum = &slot.children[2];
    assert_eq!(
        drum.children
            .iter()
            .map(|row| row.label.as_str())
            .collect::<Vec<_>>(),
        [
            "Kit",
            "Voice",
            "Edit",
            "Pad Tune",
            "Pad Fine",
            "Pad Level",
            "Assign",
            "Preview",
            "Follow Transp.",
            "Follow Pitch",
            "Filter",
            "Level",
            "Filter Env",
            "Load Defaults"
        ]
    );
    assert_eq!(
        drum.children[2]
            .children
            .iter()
            .map(|row| row.label.as_str())
            .collect::<Vec<_>>(),
        [
            "Sound",
            "Tune",
            "Decay",
            "Tone",
            "Attack",
            "Sweep Pitch",
            "Sweep Time",
            "Noise",
            "Level"
        ]
    );
    assert!(menu.item_for_key("instruments.0.noteBehavior").is_none());
    assert!(menu
        .item_for_key("instruments.0.drum.ampEnv.attackMs")
        .is_none());
    assert!(menu
        .item_for_key("instruments.0.drum.filterEnv.attackMs")
        .is_some());
    assert!(menu.focus_current_group_label("Drum"));
    let _ = menu.press();
    assert_eq!(menu.snapshot().lines.len(), 8);
    assert!(menu.focus_item_key("instruments.0.drum.voices.0.tonePct"));
    let _ = menu.press();
    menu.turn(1);
    assert_eq!(
        menu.number_for_key("instruments.0.drum.voices.0.tonePct"),
        Some(36)
    );
    menu.back();
    assert!(!menu.state.editing);
    assert!(menu.focus_item_key("instruments.0.drum.voices.0.levelPct"));
    let snapshot = menu.snapshot();
    assert_eq!(snapshot.lines.len(), 8);
    let selected_row = snapshot.selected_row.unwrap();
    assert!(snapshot.lines[selected_row].starts_with("  Level"));
}

#[test]
fn drum_voice_labels_follow_current_sound_and_style_defaults() {
    let menu = drum_menu();
    let voice = menu.item_for_key("instruments.0.drum.voice").unwrap();
    assert!(
        matches!(&voice.value, NativeMenuValue::Enum { options, selected }
        if options == &["V1: Kick", "V2: Snare", "V3: Closed Hat", "V4: Open Hat", "V5: Low Tom", "V6: High Tom", "V7: Clap", "V8: Rim"] && *selected == 0)
    );
    for (index, decay, tone, sweep_semis, sweep_ms, noise_mix_pct, level_pct) in [
        (0, 420, 35, 24, 55, 12, 100),
        (1, 220, 70, 3, 25, 80, 100),
        (2, 85, 90, 0, 0, 95, 100),
        (3, 650, 85, 0, 0, 95, 100),
        (4, 500, 50, 8, 70, 15, 100),
        (5, 320, 60, 6, 50, 15, 100),
        (6, 240, 80, 0, 0, 95, 100),
        (7, 95, 80, 0, 0, 35, 100),
    ] {
        let instruments = [instrument(InstrumentType::Drum)];
        let mut cfg = config();
        cfg.instruments = &instruments;
        let voices = [index];
        cfg.instrument_drum_selected_voices = &voices;
        let menu = NativeMenuModel::new(cfg);
        for (field, value, min, max, step) in [
            ("tuneSemis", 0, -12, 12, 1),
            ("decayMs", decay, 20, 2000, 5),
            ("tonePct", tone, 0, 100, 1),
            ("attackMs", 0, 0, 50, 1),
            ("sweepSemis", sweep_semis, 0, 36, 1),
            ("sweepMs", sweep_ms, 0, 200, 1),
            ("noiseMixPct", noise_mix_pct, 0, 100, 1),
            ("levelPct", level_pct, 0, 100, 1),
        ] {
            let key = format!("instruments.0.drum.voices.{index}.{field}");
            assert!(
                matches!(menu.item_for_key(&key).unwrap().value,
                NativeMenuValue::Number { value: current, min: low, max: high, step: increment, ..  }
                if (current, low, high, increment) == (value, min, max, step)),
                "{key}"
            );
        }
    }

    let mut instruments = [instrument(InstrumentType::Drum)];
    instruments[0].drum_config = serde_json::json!({"voices": [{
        "sound": "snare", "tuneSemis": -3, "decayMs": 314, "tonePct": 44, "attackMs": 12
    }]})
    .into();
    let mut cfg = config();
    cfg.instruments = &instruments;
    let mut menu = NativeMenuModel::new(cfg.clone());
    assert!(menu.focus_item_key("instruments.0.drum.voices.0.sound"));
    assert!(menu
        .snapshot()
        .lines
        .iter()
        .any(|line| line == "  Sound Snare"));
    let label = menu.item_for_key("instruments.0.drum.voice").unwrap();
    assert!(
        matches!(&label.value, NativeMenuValue::Enum { options, .. } if options[0] == "V1: Snare")
    );
    assert_eq!(
        menu.number_for_key("instruments.0.drum.voices.0.decayMs"),
        Some(314)
    );
    for (field, value) in [
        ("sweepSemis", 3),
        ("sweepMs", 25),
        ("noiseMixPct", 80),
        ("levelPct", 100),
    ] {
        assert_eq!(
            menu.number_for_key(&format!("instruments.0.drum.voices.0.{field}")),
            Some(value)
        );
    }
    let mut instruments = [instrument(InstrumentType::Drum)];
    instruments[0].drum_config = serde_json::json!({"voices": [{"sound": "clap"}]}).into();
    cfg.instruments = &instruments;
    menu.rebuild(&cfg);
    assert!(menu.focus_item_key("instruments.0.drum.voices.0.sound"));
    assert!(menu
        .snapshot()
        .lines
        .iter()
        .any(|line| line == "  Sound Clap"));
    let label = menu.item_for_key("instruments.0.drum.voice").unwrap();
    assert!(
        matches!(&label.value, NativeMenuValue::Enum { options, .. } if options[0] == "V1: Clap")
    );
    assert_eq!(
        menu.number_for_key("instruments.0.drum.voices.0.decayMs"),
        Some(240)
    );
    assert_eq!(
        menu.number_for_key("instruments.0.drum.voices.0.tonePct"),
        Some(80)
    );
    for (field, value) in [
        ("sweepSemis", 0),
        ("sweepMs", 0),
        ("noiseMixPct", 95),
        ("levelPct", 100),
    ] {
        assert_eq!(
            menu.number_for_key(&format!("instruments.0.drum.voices.0.{field}")),
            Some(value)
        );
    }
    assert!(menu
        .item_for_key("instruments.0.synth.amp.gainPct")
        .is_none());
}

#[test]
fn drum_slot_filter_volume_actions_and_binding_picker_keep_voice_scope() {
    let menu = drum_menu();
    assert!(matches!(
        menu.item_for_key("instruments.0.drum.filter.cutoffHz")
            .unwrap()
            .value,
        NativeMenuValue::Number {
            min: 0,
            max: 255,
            step: 1,
            ..
        }
    ));
    assert_eq!(
        menu.number_for_key("instruments.0.drum.amp.gainPct"),
        Some(80)
    );
    assert_eq!(
        menu.number_for_key("instruments.0.drum.amp.velocitySensitivityPct"),
        Some(100)
    );
    assert!(
        matches!(&menu.item_for_key("instruments.0.drum.filter.type").unwrap().value,
        NativeMenuValue::Enum { options, selected } if options == &["lowpass", "highpass", "bandpass", "notch"] && options[*selected] == "lowpass")
    );
    for (key, effect) in [
        (
            "drum.assign.0.0",
            PlatformAction::DrumAssign { slot: 0, voice: 0 },
        ),
        (
            "drum.preview.0.0",
            PlatformAction::DrumPreview { slot: 0, voice: 0 },
        ),
    ] {
        assert_eq!(
            menu.item_for_key(key).unwrap().value,
            NativeMenuValue::Action(NativeMenuAction::PlatformEffect(effect))
        );
    }
    let picker = menu.item_for_key("aux:0:turn").expect("Aux picker");
    let drum = picker
        .children
        .iter()
        .find(|item| item.label == "Shape")
        .unwrap()
        .children[0]
        .children
        .iter()
        .find(|item| item.label == "Drum")
        .unwrap();
    assert_eq!(
        drum.children
            .iter()
            .map(|row| row.label.as_str())
            .collect::<Vec<_>>(),
        [
            "Voice",
            "Edit",
            "Follow Transp.",
            "Follow Pitch",
            "Filter",
            "Level",
            "Filter Env"
        ]
    );
    fn offered<'a>(item: &'a NativeMenuItem, out: &mut Vec<&'a NativeParamBindingSpec>) {
        if let NativeMenuValue::Action(NativeMenuAction::SetParamBinding { binding, .. }) =
            &item.value
        {
            out.push(binding);
        }
        for child in &item.children {
            offered(child, out);
        }
    }
    let mut found = Vec::new();
    offered(drum, &mut found);
    let bindings = found
        .iter()
        .map(|binding| (binding.key.as_str(), binding.label.as_deref().unwrap_or("")))
        .collect::<Vec<_>>();
    assert_eq!(
        bindings,
        [
            ("instruments.0.drum.voice", "Voice"),
            ("instruments.0.drum.voices.0.tuneSemis", "V1 Tune"),
            ("instruments.0.drum.voices.0.decayMs", "V1 Decay"),
            ("instruments.0.drum.voices.0.tonePct", "V1 Tone"),
            ("instruments.0.drum.voices.0.attackMs", "V1 Attack"),
            ("instruments.0.drum.voices.0.sweepSemis", "V1 Sweep Pitch"),
            ("instruments.0.drum.voices.0.sweepMs", "V1 Sweep Time"),
            ("instruments.0.drum.voices.0.noiseMixPct", "V1 Noise"),
            ("instruments.0.drum.voices.0.levelPct", "V1 Level"),
            ("instruments.0.drum.followTranspose", "Follow Transp."),
            ("instruments.0.drum.followPitch", "Follow Pitch"),
            ("instruments.0.drum.filter.type", "Type"),
            ("instruments.0.drum.filter.cutoffHz", "Cutoff"),
            ("instruments.0.drum.filter.resonance", "Res"),
            ("instruments.0.drum.filter.envAmountPct", "Env Amount"),
            ("instruments.0.drum.filter.keyTrackingPct", "Key Tracking"),
            ("instruments.0.drum.amp.gainPct", "Gain"),
            ("instruments.0.drum.amp.velocitySensitivityPct", "Vel Sens"),
            ("instruments.0.drum.baseVelocity", "Base Vel"),
            ("instruments.0.drum.velocityLevelsEnabled", "Vel Levels"),
            ("instruments.0.drum.velocityLevels.high", "High"),
            ("instruments.0.drum.velocityLevels.medium", "Medium"),
            ("instruments.0.drum.velocityLevels.low", "Low"),
            ("instruments.0.velocityScalePct", "Vel Scale"),
            ("instruments.0.velocityCurve", "Vel Curve"),
            ("instruments.0.drum.filterEnv.attackMs", "Attack"),
            ("instruments.0.drum.filterEnv.decayMs", "Decay"),
            ("instruments.0.drum.filterEnv.sustainPct", "Sustain"),
            ("instruments.0.drum.filterEnv.releaseMs", "Release"),
        ]
    );
    assert!(find_item_by_key(&picker, "aux:0:turn.instruments.0.drum.voices.0.sound").is_none());
    let instruments = [instrument(InstrumentType::Drum)];
    let mut cfg = config();
    cfg.instruments = &instruments;
    let picker = NativeMenuModel::new(cfg.clone())
        .item_for_key("xy:x")
        .unwrap();
    let numeric = keep_numeric_binding_item(picker, "xy:x").unwrap();
    assert!(find_item_by_key(&numeric, "xy:x.instruments.0.type").is_none());
    assert!(find_item_by_key(&numeric, "xy:x.instruments.0.drum.voice").is_none());
    assert!(find_item_by_key(&numeric, "xy:x.instruments.0.drum.voices.0.sound").is_none());
    assert!(find_item_by_key(&numeric, "xy:x.instruments.0.drum.voices.0.decayMs").is_some());
    cfg.instrument_drum_selected_voices = &[5];
    let menu = NativeMenuModel::new(cfg);
    let picker = menu.item_for_key("aux:0:turn").unwrap();
    let key = "aux:0:turn.instruments.0.drum.voices.5.decayMs";
    let item = find_item_by_key(&picker, key).unwrap();
    assert!(matches!(&item.value,
        NativeMenuValue::Action(NativeMenuAction::SetParamBinding { binding, .. })
        if binding.label.as_deref() == Some("V6 Decay")));
    assert!(find_item_by_key(&picker, "aux:0:turn.instruments.0.drum.voices.0.decayMs").is_none());
}

#[test]
fn drum_help_covers_voice_edits_and_actions() {
    let is_drum_action = |key: &str| {
        key.starts_with("action:drum.assign:") || key.starts_with("action:drum.preview:")
    };
    let menu = drum_menu();
    let targets = menu
        .help_targets()
        .into_iter()
        .filter(|target| {
            target.key.contains(".drum.")
                || is_drum_action(&target.key)
                || target.path.contains(" > Drum")
                    && !target.path.contains(" > Drum Preview")
                    && !target.path.contains("Click:")
                    && !target.path.contains("Action:")
        })
        .collect::<Vec<_>>();
    assert!(targets
        .iter()
        .any(|target| target.key == "key:instruments.*.drum.voice"));
    for field in ["sweepSemis", "sweepMs", "noiseMixPct", "levelPct"] {
        assert!(targets
            .iter()
            .any(|target| { target.key == format!("key:instruments.*.drum.voices.*.{field}") }));
    }
    for target in targets {
        let entry = crate::native_help::resolve_native_help_entry(&target)
            .unwrap_or_else(|| panic!("Drum help missing: {target:?}"));
        assert!(
            entry.key.contains(".drum.")
                || entry.key.contains(".tile.")
                || is_drum_action(&entry.key)
                || entry.path.contains("Instrument * > Drum")
                || entry.key.starts_with("key:instruments.*.velocity")
                || entry.key == "action:type_defaults",
            "{target:?} resolved to {}",
            entry.key
        );
    }
}
