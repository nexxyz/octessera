use super::*;

fn fm_menu() -> NativeMenuModel {
    let instruments = [instrument(InstrumentType::Fm)];
    let mut cfg = config();
    cfg.instruments = &instruments;
    NativeMenuModel::new(cfg)
}

fn fm_item<'a>(menu: &'a NativeMenuModel, field: &str) -> &'a NativeMenuItem {
    find_item_by_key(&menu.root, &format!("instruments.0.fm.{field}"))
        .unwrap_or_else(|| panic!("FM menu missing {field}"))
}

#[test]
fn fm_type_and_eight_group_rows_use_standard_navigation() {
    let mut menu = fm_menu();
    assert!(menu.focus_item_key("instruments.0.type"));
    assert!(
        matches!(&menu.current_item().value, NativeMenuValue::Enum { options, selected }
        if options == &["none", "synth", "sampler", "midi", "fm", "pluck", "drum", "midi_drum"] && options[*selected] == "fm")
    );
    assert!(menu.snapshot().lines.iter().any(|line| line == "  Type FM"));
    let slot = &menu.root.children[2].children[0];
    assert_eq!(slot.label, "I1: FM direct");
    assert_eq!(
        slot.children
            .iter()
            .map(|row| row.label.as_str())
            .collect::<Vec<_>>(),
        [
            "Type",
            "Note Mode",
            "Note Off",
            "Gate Mode",
            "Gate",
            "FM",
            "Mixer",
            "Signal",
            "Bend Range",
            "Bend",
            "Vibrato",
            "Glide",
            "Unison",
            "Max Voices",
            "Auto Label",
            "Name",
            "Slot Actions"
        ]
    );
    let vibrato = &slot.children[10];
    assert_eq!(
        vibrato
            .children
            .iter()
            .map(|row| (row.label.as_str(), row.key.as_deref()))
            .collect::<Vec<_>>(),
        [
            ("Enabled", Some("instruments.0.vibrato.enabled")),
            ("Depth", Some("instruments.0.vibrato.depthCents")),
            ("Rate Mode", Some("instruments.0.vibrato.rateMode")),
            ("Rate", Some("instruments.0.vibrato.rateHz")),
            ("Delay", Some("instruments.0.vibrato.delayMs")),
            ("Phase", Some("instruments.0.vibrato.phaseDeg")),
        ]
    );
    let glide_unison = slot.children[11..13]
        .iter()
        .flat_map(|group| &group.children)
        .map(|row| (row.label.as_str(), row.key.as_deref()))
        .collect::<Vec<_>>();
    assert_eq!(
        glide_unison,
        [
            ("Time", Some("instruments.0.glide.timeMs")),
            ("Mode", Some("instruments.0.glide.mode")),
            ("Voices", Some("instruments.0.unison.voices")),
            ("Detune", Some("instruments.0.unison.detuneCents")),
        ]
    );
    let fm = &slot.children[5];
    assert_eq!(
        fm.children
            .iter()
            .map(|row| row.label.as_str())
            .collect::<Vec<_>>(),
        [
            "Preset",
            "Tone",
            "Index Env",
            "Filter",
            "Level",
            "Amp Env",
            "Filter Env",
            "Load Defaults"
        ]
    );
    assert_eq!(fm.children.len(), 8);
    assert_eq!(
        fm.children[1]
            .children
            .iter()
            .map(|item| item.label.as_str())
            .collect::<Vec<_>>(),
        [
            "Ratio",
            "Fine",
            "Index",
            "Vel to Index",
            "Mod Shape",
            "Mod Mix"
        ]
    );
    assert_eq!(fm.children[2].children.len(), 4);
    let fm_bindings = super::super::binding_tree::binding_tree_from_menu_item(fm, "aux.turn.0")
        .expect("FM numeric binding groups");
    assert_eq!(fm_bindings.label, "FM");
    assert!(menu.focus_current_group_label("FM"));
    let _ = menu.press();
    assert_eq!(menu.snapshot().lines.len(), 8);
    assert!(menu.focus_item_key("instruments.0.fm.ratio"));
    assert!(menu
        .snapshot()
        .lines
        .iter()
        .any(|line| line == "  Ratio 2:1"));
    let _ = menu.press();
    menu.turn(1);
    assert_eq!(
        menu.value_for_key("instruments.0.fm.ratio"),
        Some("3".into())
    );
    assert!(menu
        .snapshot()
        .lines
        .iter()
        .any(|line| line.contains("3:1")));
}

#[test]
fn fm_picker_exposes_ratio_filter_type_and_every_shaping_row() {
    let mut instruments = [instrument(InstrumentType::Fm)];
    instruments[0].fm_config = serde_json::json!({
        "index": 87, "amp": { "gainPct": 23 },
        "filter": { "cutoffHz": 4000, "resonance": 64, "type": "notch" },
        "ratio": "8"
    })
    .into();
    let mut cfg = config();
    cfg.instruments = &instruments;
    let mut menu = NativeMenuModel::new(cfg);
    assert_eq!(menu.number_for_key("instruments.0.fm.index"), Some(87));
    assert_eq!(
        menu.number_for_key("instruments.0.fm.amp.gainPct"),
        Some(23)
    );
    assert_eq!(
        menu.number_for_key("instruments.0.fm.filter.cutoffHz"),
        Some(crate::native_runner::cutoff_hz_to_display(4000))
    );
    assert!(menu.focus_item_key("aux:0:turn.instruments.0.fm.index"));
    assert!(menu
        .snapshot()
        .lines
        .iter()
        .any(|line| line == " !FM Index"));
    let picker = menu.item_for_key("aux:0:turn").expect("Aux binding picker");
    let shape = picker
        .children
        .iter()
        .find(|item| item.label == "Shape")
        .unwrap();
    let slot = &shape.children[0];
    let fm = slot
        .children
        .iter()
        .find(|item| item.label == "FM")
        .unwrap();
    assert_eq!(
        fm.children
            .iter()
            .map(|item| item.label.as_str())
            .collect::<Vec<_>>(),
        [
            "Tone",
            "Index Env",
            "Filter",
            "Level",
            "Amp Env",
            "Filter Env"
        ]
    );
    let candidates = fm
        .children
        .iter()
        .flat_map(|group| group.children.iter())
        .map(|item| {
            let NativeMenuValue::Action(NativeMenuAction::SetParamBinding { binding, .. }) =
                &item.value
            else {
                panic!("expected FM binding action");
            };
            assert!(item.label.starts_with("FM ") || item.label.starts_with("Vel "));
            assert_eq!(binding.label.as_deref(), Some(item.label.as_str()));
            (binding.key.as_str(), binding.min, binding.max, binding.step)
        })
        .collect::<Vec<_>>();
    assert_eq!(
        candidates
            .iter()
            .map(|candidate| candidate.0)
            .collect::<Vec<_>>(),
        [
            "instruments.0.fm.ratio",
            "instruments.0.fm.ratioFineCents",
            "instruments.0.fm.index",
            "instruments.0.fm.velocityToIndexPct",
            "instruments.0.fm.modShapePct",
            "instruments.0.fm.modMixPct",
            "instruments.0.fm.indexEnv.attackMs",
            "instruments.0.fm.indexEnv.decayMs",
            "instruments.0.fm.indexEnv.sustainPct",
            "instruments.0.fm.indexEnv.releaseMs",
            "instruments.0.fm.filter.type",
            "instruments.0.fm.filter.cutoffHz",
            "instruments.0.fm.filter.resonance",
            "instruments.0.fm.filter.envAmountPct",
            "instruments.0.fm.filter.keyTrackingPct",
            "instruments.0.fm.amp.gainPct",
            "instruments.0.fm.amp.velocitySensitivityPct",
            "instruments.0.velocityScalePct",
            "instruments.0.velocityCurve",
            "instruments.0.fm.ampEnv.attackMs",
            "instruments.0.fm.ampEnv.decayMs",
            "instruments.0.fm.ampEnv.sustainPct",
            "instruments.0.fm.ampEnv.releaseMs",
            "instruments.0.fm.filterEnv.attackMs",
            "instruments.0.fm.filterEnv.decayMs",
            "instruments.0.fm.filterEnv.sustainPct",
            "instruments.0.fm.filterEnv.releaseMs",
        ]
    );
    for expected in [
        ("instruments.0.fm.ratio", None, None, None),
        (
            "instruments.0.fm.ratioFineCents",
            Some(-100),
            Some(100),
            Some(1),
        ),
        ("instruments.0.fm.index", Some(0), Some(100), Some(1)),
        ("instruments.0.fm.filter.type", None, None, None),
        (
            "instruments.0.fm.filter.cutoffHz",
            Some(0),
            Some(255),
            Some(1),
        ),
        (
            "instruments.0.fm.amp.velocitySensitivityPct",
            Some(0),
            Some(100),
            Some(1),
        ),
    ] {
        assert!(candidates.contains(&expected), "{expected:?}");
    }

    let synth = NativeMenuModel::new(config());
    assert!(synth
        .item_for_key("aux:0:turn.instruments.0.synth.amp.gainPct")
        .is_some());
    assert!(synth
        .item_for_key("aux:0:turn.instruments.0.fm.index")
        .is_none());
}

#[test]
fn fm_fine_cents_display_signed_values_and_back_returns_to_tone_row() {
    let mut menu = fm_menu();
    let key = "instruments.0.fm.ratioFineCents";
    assert!(menu.focus_item_key(key));
    let selected_row = menu.snapshot().selected_row.unwrap();
    assert_eq!(menu.snapshot().lines[selected_row], "  Fine +0c");

    let _ = menu.press();
    menu.turn(25);
    let snapshot = menu.snapshot();
    let selected_row = snapshot.selected_row.unwrap();
    assert_eq!(snapshot.lines[selected_row], "  Fine +25c");

    menu.turn(-50);
    let snapshot = menu.snapshot();
    let selected_row = snapshot.selected_row.unwrap();
    assert_eq!(snapshot.lines[selected_row], "  Fine -25c");

    menu.turn(25);
    let snapshot = menu.snapshot();
    let selected_row = snapshot.selected_row.unwrap();
    assert_eq!(snapshot.lines[selected_row], "  Fine +0c");

    menu.back();
    let snapshot = menu.snapshot();
    let selected_row = snapshot.selected_row.unwrap();
    assert_eq!(snapshot.lines[selected_row], "  Fine +0c");

    menu.back();
    assert_eq!(menu.current_label(), Some("Tone"));
}

#[test]
fn fm_defaults_ranges_and_saved_values_are_independent_from_synth() {
    let mut slot = crate::native_runner::NativeInstrumentSlot::new(0);
    slot.kind = InstrumentType::Fm;
    let instruments = [slot];
    let mut cfg = config();
    cfg.instruments = &instruments;
    let menu = NativeMenuModel::new(cfg);
    assert!(
        matches!(&fm_item(&menu, "ratio").value, NativeMenuValue::Enum { options, selected }
        if options == &["0.5", "1", "2", "3", "4", "5", "6", "8"] && options[*selected] == "2")
    );
    for (field, expected, min, max, step) in [
        ("index", 50, 0, 100, 1),
        ("ratioFineCents", 0, -100, 100, 1),
        ("velocityToIndexPct", 0, 0, 100, 1),
        ("modShapePct", 0, 0, 100, 1),
        ("modMixPct", 0, 0, 100, 1),
        ("indexEnv.attackMs", 0, 0, 5000, 5),
        ("indexEnv.decayMs", 250, 0, 5000, 5),
        ("indexEnv.sustainPct", 20, 0, 100, 1),
        ("indexEnv.releaseMs", 120, 0, 10000, 5),
        ("amp.gainPct", 80, 0, 100, 1),
        ("amp.velocitySensitivityPct", 100, 0, 100, 1),
        ("ampEnv.attackMs", 5, 0, 5000, 5),
        ("ampEnv.decayMs", 300, 0, 5000, 5),
        ("ampEnv.sustainPct", 70, 0, 100, 1),
        ("ampEnv.releaseMs", 350, 0, 10000, 5),
        ("filterEnv.attackMs", 5, 0, 5000, 5),
        ("filterEnv.decayMs", 120, 0, 5000, 5),
        ("filterEnv.sustainPct", 70, 0, 100, 1),
        ("filterEnv.releaseMs", 180, 0, 10000, 5),
        ("filter.resonance", 0, 0, 100, 1),
        ("filter.envAmountPct", 0, -100, 100, 1),
        ("filter.keyTrackingPct", 0, 0, 100, 1),
    ] {
        assert!(
            matches!(fm_item(&menu, field).value, NativeMenuValue::Number { value, min: low, max: high, step: increment, ..  }
            if (value, low, high, increment) == (expected, min, max, step)),
            "{field}"
        );
    }
    assert!(matches!(
        fm_item(&menu, "filter.cutoffHz").value,
        NativeMenuValue::Number {
            min: 0,
            max: 255,
            step: 1,
            ..
        }
    ));
    assert!(
        matches!(&fm_item(&menu, "filter.type").value, NativeMenuValue::Enum { options, selected }
        if options == &["lowpass", "highpass", "bandpass", "notch"] && options[*selected] == "lowpass")
    );

    let mut instruments = [instrument(InstrumentType::Fm)];
    instruments[0].fm_config = serde_json::json!({
        "ratio": "0.5", "index": 87, "filter": { "type": "notch", "cutoffHz": 4000 },
        "amp": { "gainPct": 23 }, "indexEnv": { "decayMs": 400 }
    })
    .into();
    let mut cfg = config();
    cfg.instruments = &instruments;
    let menu = NativeMenuModel::new(cfg);
    assert_eq!(
        menu.value_for_key("instruments.0.fm.ratio"),
        Some("0.5".into())
    );
    for field in [
        "ratioFineCents",
        "velocityToIndexPct",
        "modShapePct",
        "modMixPct",
    ] {
        assert_eq!(
            menu.number_for_key(&format!("instruments.0.fm.{field}")),
            Some(0)
        );
    }
    assert!(matches!(
        fm_item(&menu, "index").value,
        NativeMenuValue::Number { value: 87, .. }
    ));
    assert!(matches!(
        fm_item(&menu, "amp.gainPct").value,
        NativeMenuValue::Number { value: 23, .. }
    ));
    assert!(matches!(
        fm_item(&menu, "indexEnv.decayMs").value,
        NativeMenuValue::Number { value: 400, .. }
    ));
    assert!(matches!(
        fm_item(&menu, "filter.type").value,
        NativeMenuValue::Enum { selected: 3, .. }
    ));
    assert!(find_item_by_key(&menu.root, "instruments.0.synth.amp.gainPct").is_none());
}

#[test]
fn fm_enum_and_group_help_resolve_to_fm_entries() {
    let menu = fm_menu();
    let targets = menu
        .help_targets()
        .into_iter()
        .filter(|target| target.key.contains(".fm.") || target.path.contains(" > FM"))
        .collect::<Vec<_>>();
    assert!(targets
        .iter()
        .any(|target| target.key.ends_with(".fm.ratio")));
    for field in [
        "ratioFineCents",
        "velocityToIndexPct",
        "modShapePct",
        "modMixPct",
    ] {
        assert!(targets
            .iter()
            .any(|target| target.key == format!("key:instruments.*.fm.{field}")));
    }
    assert!(targets
        .iter()
        .any(|target| target.kind == "group" && target.path.ends_with(" > FM")));
    for target in targets {
        let entry = crate::native_help::resolve_native_help_entry(&target)
            .unwrap_or_else(|| panic!("FM help missing: {target:?}"));
        assert!(
            entry.key.contains(".fm.")
                || entry.path.contains("Instrument * > FM")
                || entry.key.starts_with("key:instruments.*.velocity")
                || entry.key == "action:type_defaults",
            "{target:?} resolved to {}",
            entry.key
        );
    }
}
