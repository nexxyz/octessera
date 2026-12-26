use super::*;
use crate::native_menu::binding_picker::keep_numeric_binding_item;

fn pluck_menu() -> NativeMenuModel {
    let instruments = [instrument(InstrumentType::Pluck)];
    let mut cfg = config();
    cfg.instruments = &instruments;
    NativeMenuModel::new(cfg)
}

#[test]
fn plucked_type_and_eight_rows_use_standard_oled_navigation() {
    let mut menu = pluck_menu();
    assert!(menu.focus_item_key("instruments.0.type"));
    assert!(
        matches!(&menu.current_item().value, NativeMenuValue::Enum { options, selected }
        if options == &["none", "synth", "sampler", "midi", "fm", "pluck", "drum", "midi_drum"] && options[*selected] == "pluck")
    );
    assert!(menu
        .snapshot()
        .lines
        .iter()
        .any(|line| line == "  Type Plucked"));
    let slot = &menu.root.children[2].children[0];
    assert_eq!(slot.label, "I1: Plucked direct");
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
            "Plucked",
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
    assert_eq!(
        slot.children[5]
            .children
            .iter()
            .map(|row| row.label.as_str())
            .collect::<Vec<_>>(),
        [
            "Preset",
            "String",
            "Filter",
            "Level",
            "Amp Env",
            "Filter Env",
            "Load Defaults"
        ]
    );
    assert_eq!(
        slot.children[5].children[1]
            .children
            .iter()
            .map(|row| row.label.as_str())
            .collect::<Vec<_>>(),
        [
            "Decay",
            "Brightness",
            "Pick Pos",
            "Pick Depth",
            "Stiffness",
            "Body Amt",
            "Body Freq"
        ]
    );
    assert!(menu.focus_current_group_label("Plucked"));
    let _ = menu.press();
    assert_eq!(menu.snapshot().lines.len(), 7);
    assert!(menu.focus_item_key("instruments.0.pluck.decayMs"));
    let snapshot = menu.snapshot();
    assert!(
        snapshot.lines.iter().any(|line| line == "  Decay 1.07s"),
        "{:?}",
        snapshot.lines
    );
    assert!(snapshot.lines.iter().any(|line| line == "  Brightness 65%"));
    assert!(snapshot.lines.iter().any(|line| line == "  Pick Pos 25%"));
    let _ = menu.press();
    menu.turn(1);
    assert_eq!(
        menu.number_for_key("instruments.0.pluck.decayMs"),
        Some(1075)
    );
    menu.back();
    assert!(!menu.state.editing);
    assert_eq!(
        menu.number_for_key("instruments.0.pluck.decayMs"),
        Some(1075)
    );
    assert!(menu.focus_item_key("instruments.0.pluck.bodyFrequencyHz"));
    let snapshot = menu.snapshot();
    assert_eq!(snapshot.lines.len(), 7);
    let selected_row = snapshot.selected_row.unwrap();
    assert!(snapshot.lines[selected_row].starts_with("  Body Freq"));
    menu.back();
    assert_eq!(menu.current_label(), Some("String"));
}

#[test]
fn plucked_defaults_ranges_and_saved_values_stay_in_own_block() {
    let mut slot = crate::native_runner::NativeInstrumentSlot::new(0);
    slot.kind = InstrumentType::Pluck;
    let instruments = [slot];
    let mut cfg = config();
    cfg.instruments = &instruments;
    let menu = NativeMenuModel::new(cfg);
    for (field, value, min, max, step) in [
        ("decayMs", 1070, 100, 5000, 5),
        ("brightnessPct", 65, 0, 100, 1),
        ("pickPositionPct", 25, 5, 50, 1),
        ("pickDepthPct", 65, 0, 100, 1),
        ("dispersionPct", 0, 0, 100, 1),
        ("bodyAmountPct", 0, 0, 100, 1),
        ("bodyFrequencyHz", 500, 100, 2000, 1),
        ("filter.resonance", 0, 0, 100, 1),
        ("filter.envAmountPct", 0, -100, 100, 1),
        ("filter.keyTrackingPct", 0, 0, 100, 1),
        ("amp.gainPct", 80, 0, 100, 1),
        ("amp.velocitySensitivityPct", 100, 0, 100, 1),
        ("ampEnv.attackMs", 0, 0, 5000, 5),
        ("ampEnv.decayMs", 300, 0, 5000, 5),
        ("ampEnv.sustainPct", 100, 0, 100, 1),
        ("ampEnv.releaseMs", 900, 0, 10000, 5),
        ("filterEnv.attackMs", 5, 0, 5000, 5),
        ("filterEnv.decayMs", 120, 0, 5000, 5),
        ("filterEnv.sustainPct", 70, 0, 100, 1),
        ("filterEnv.releaseMs", 180, 0, 10000, 5),
    ] {
        let key = format!("instruments.0.pluck.{field}");
        let item = menu
            .item_for_key(&key)
            .unwrap_or_else(|| panic!("missing {key}"));
        assert!(
            matches!(item.value, NativeMenuValue::Number { value: current, min: low, max: high, step: increment, ..  }
            if (current, low, high, increment) == (value, min, max, step)),
            "{key}"
        );
    }
    assert!(matches!(
        menu.item_for_key("instruments.0.pluck.filter.cutoffHz")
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
        menu.number_for_key("instruments.0.pluck.filter.cutoffHz"),
        Some(crate::native_runner::cutoff_hz_to_display(8000))
    );
    assert!(
        matches!(&menu.item_for_key("instruments.0.pluck.filter.type").unwrap().value,
        NativeMenuValue::Enum { options, selected } if options == &["lowpass", "highpass", "bandpass", "notch"] && options[*selected] == "lowpass")
    );

    let mut instruments = [instrument(InstrumentType::Pluck)];
    instruments[0].pluck_config = serde_json::json!({
        "decayMs": 2300, "brightnessPct": 37, "pickPositionPct": 12,
        "amp": { "gainPct": 24 }, "filter": { "cutoffHz": 4000, "type": "notch" }
    })
    .into();
    let mut cfg = config();
    cfg.instruments = &instruments;
    let menu = NativeMenuModel::new(cfg);
    assert_eq!(
        menu.number_for_key("instruments.0.pluck.decayMs"),
        Some(2300)
    );
    assert_eq!(
        menu.number_for_key("instruments.0.pluck.brightnessPct"),
        Some(37)
    );
    assert_eq!(
        menu.number_for_key("instruments.0.pluck.pickPositionPct"),
        Some(12)
    );
    for (field, value) in [
        ("pickDepthPct", 65),
        ("dispersionPct", 0),
        ("bodyAmountPct", 0),
        ("bodyFrequencyHz", 500),
    ] {
        assert_eq!(
            menu.number_for_key(&format!("instruments.0.pluck.{field}")),
            Some(value)
        );
    }
    assert_eq!(
        menu.number_for_key("instruments.0.pluck.amp.gainPct"),
        Some(24)
    );
    assert_eq!(
        menu.number_for_key("instruments.0.pluck.filter.cutoffHz"),
        Some(crate::native_runner::cutoff_hz_to_display(4000))
    );
    assert!(matches!(
        menu.item_for_key("instruments.0.pluck.filter.type")
            .unwrap()
            .value,
        NativeMenuValue::Enum { selected: 3, .. }
    ));
    assert!(menu
        .item_for_key("instruments.0.synth.amp.gainPct")
        .is_none());
    assert!(menu.item_for_key("instruments.0.fm.index").is_none());
}

#[test]
fn plucked_picker_offers_its_shaping_controls_but_not_structural_targets() {
    let menu = pluck_menu();
    let picker = menu.item_for_key("aux:0:turn").expect("Aux binding picker");
    let plucked = picker
        .children
        .iter()
        .find(|row| row.label == "Shape")
        .unwrap()
        .children[0]
        .children
        .iter()
        .find(|row| row.label == "Plucked")
        .unwrap();
    assert_eq!(
        plucked
            .children
            .iter()
            .map(|row| row.label.as_str())
            .collect::<Vec<_>>(),
        ["String", "Filter", "Level", "Amp Env", "Filter Env"]
    );
    let bindings = plucked
        .children
        .iter()
        .flat_map(|group| group.children.iter())
        .map(|item| {
            let NativeMenuValue::Action(NativeMenuAction::SetParamBinding { binding, .. }) =
                &item.value
            else {
                panic!("expected Plucked binding action");
            };
            (binding.key.as_str(), binding.min, binding.max)
        })
        .collect::<Vec<_>>();
    assert_eq!(
        bindings.iter().map(|binding| binding.0).collect::<Vec<_>>(),
        [
            "instruments.0.pluck.decayMs",
            "instruments.0.pluck.brightnessPct",
            "instruments.0.pluck.pickPositionPct",
            "instruments.0.pluck.pickDepthPct",
            "instruments.0.pluck.dispersionPct",
            "instruments.0.pluck.bodyAmountPct",
            "instruments.0.pluck.bodyFrequencyHz",
            "instruments.0.pluck.filter.type",
            "instruments.0.pluck.filter.cutoffHz",
            "instruments.0.pluck.filter.resonance",
            "instruments.0.pluck.filter.envAmountPct",
            "instruments.0.pluck.filter.keyTrackingPct",
            "instruments.0.pluck.amp.gainPct",
            "instruments.0.pluck.amp.velocitySensitivityPct",
            "instruments.0.velocityScalePct",
            "instruments.0.velocityCurve",
            "instruments.0.pluck.ampEnv.attackMs",
            "instruments.0.pluck.ampEnv.decayMs",
            "instruments.0.pluck.ampEnv.sustainPct",
            "instruments.0.pluck.ampEnv.releaseMs",
            "instruments.0.pluck.filterEnv.attackMs",
            "instruments.0.pluck.filterEnv.decayMs",
            "instruments.0.pluck.filterEnv.sustainPct",
            "instruments.0.pluck.filterEnv.releaseMs",
        ]
    );
    for expected in [
        ("instruments.0.pluck.decayMs", Some(100), Some(5000)),
        ("instruments.0.pluck.pickDepthPct", Some(0), Some(100)),
        ("instruments.0.pluck.filter.type", None, None),
        ("instruments.0.pluck.filter.cutoffHz", Some(0), Some(255)),
    ] {
        assert!(bindings.contains(&expected), "{expected:?}");
    }
    let instruments = [instrument(InstrumentType::Pluck)];
    let mut cfg = config();
    cfg.instruments = &instruments;
    let picker = NativeMenuModel::new(cfg).item_for_key("xy:x").unwrap();
    let numeric = keep_numeric_binding_item(picker, "xy:x").unwrap();
    assert!(find_item_by_key(&numeric, "xy:x.instruments.0.type").is_none());
    assert!(find_item_by_key(&numeric, "xy:x.instruments.0.pluck.filter.type").is_none());
    assert!(find_item_by_key(&numeric, "xy:x.instruments.0.pluck.decayMs").is_some());
}

#[test]
fn plucked_help_resolves_for_groups_and_numeric_controls() {
    let menu = pluck_menu();
    let targets = menu
        .help_targets()
        .into_iter()
        .filter(|target| target.key.contains(".pluck.") || target.path.contains(" > Plucked"))
        .collect::<Vec<_>>();
    assert!(targets
        .iter()
        .any(|target| target.key.ends_with(".pluck.pickPositionPct")));
    for field in [
        "pickDepthPct",
        "dispersionPct",
        "bodyAmountPct",
        "bodyFrequencyHz",
    ] {
        assert!(targets
            .iter()
            .any(|target| target.key == format!("key:instruments.*.pluck.{field}")));
    }
    assert!(targets
        .iter()
        .any(|target| target.kind == "group" && target.path.ends_with(" > Plucked")));
    for target in targets {
        let entry = crate::native_help::resolve_native_help_entry(&target)
            .unwrap_or_else(|| panic!("Plucked help missing: {target:?}"));
        assert!(
            entry.key.contains(".pluck.")
                || entry.path.contains("Instrument * > Plucked")
                || entry.key.starts_with("key:instruments.*.velocity")
                || entry.key == "action:type_defaults",
            "{target:?} resolved to {}",
            entry.key
        );
    }
}
