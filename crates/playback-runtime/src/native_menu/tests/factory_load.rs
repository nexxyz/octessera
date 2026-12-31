use super::*;

#[test]
fn factory_load_lists_are_type_specific_and_emit_exact_platform_effects() {
    let presets = |family: &str| {
        crate::instrument_presets::instrument_presets(family)
            .iter()
            .map(|preset| (preset.id.as_str(), preset.label.as_str()))
            .collect::<Vec<_>>()
    };
    assert_eq!(
        presets("synth")[..3],
        [
            ("init", "Init"),
            ("round_bass", "Round Bass"),
            ("acid_bass", "Acid Bass")
        ]
    );
    for (kind, effect_kind, family, load, choices) in [
        (
            "synth",
            "synth",
            "preset",
            FactoryLoadKind::SynthPreset,
            presets("synth"),
        ),
        (
            "fm",
            "fm",
            "preset",
            FactoryLoadKind::FmPreset,
            presets("fm"),
        ),
        (
            "pluck",
            "pluck",
            "preset",
            FactoryLoadKind::PluckPreset,
            presets("pluck"),
        ),
        (
            "sampler",
            "sample",
            "kit",
            FactoryLoadKind::SampleKit,
            vec![
                ("sdbkit", "SDB Kit"),
                ("synthkit", "Synth Kit"),
                ("distkit", "Dist Kit"),
            ],
        ),
        (
            "drum",
            "drum",
            "kit",
            FactoryLoadKind::DrumKit,
            presets("drum"),
        ),
    ] {
        let instruments = [instrument(InstrumentType::from_wire_name(kind).unwrap())];
        let mut cfg = config();
        cfg.instruments = &instruments;
        let mut menu = NativeMenuModel::new(cfg);
        for (id, label) in choices {
            let key = format!("{effect_kind}.{family}.0.{id}");
            let effect = PlatformAction::FactoryInstrumentLoad {
                kind: load,
                slot: 0,
                id: id.into(),
            };
            assert_eq!(effect.as_wire(), format!("{effect_kind}.{family}:0:{id}"));
            let item = menu.item_for_key(&key).expect("factory load action");
            assert_eq!(item.label, label);
            assert!(menu.focus_item_key(&key));
            assert_eq!(
                menu.snapshot().selected_action,
                Some(NativeMenuAction::PlatformEffect(effect.clone()))
            );
            assert_eq!(
                menu.press(),
                Some(NativeMenuPressResult::Action(
                    NativeMenuAction::PlatformEffect(effect)
                ))
            );
        }
        for other in ["synth", "fm", "pluck", "sample", "drum"] {
            if other != effect_kind {
                assert!(menu
                    .item_for_key(&format!("{other}.kit.0.default"))
                    .is_none());
                assert!(menu
                    .item_for_key(&format!("{other}.preset.0.init"))
                    .is_none());
            }
        }
    }
    for kind in ["midi", "none"] {
        let instruments = [instrument(InstrumentType::from_wire_name(kind).unwrap())];
        let mut cfg = config();
        cfg.instruments = &instruments;
        let menu = NativeMenuModel::new(cfg);
        for key in [
            "synth.preset.0.init",
            "fm.preset.0.init",
            "pluck.preset.0.init",
            "sample.kit.0.sdbkit",
            "drum.kit.0.default",
        ] {
            assert!(menu.item_for_key(key).is_none(), "{kind}: {key}");
        }
    }
}

#[test]
fn factory_load_help_has_specific_confirmation_and_selector_copy() {
    for (kind, label, help_key, selector) in [
        (
            "synth",
            "Acid Bass",
            "action:synth.preset:0:acid_bass",
            "key:instruments.*.synth.osc1.waveform",
        ),
        (
            "fm",
            "Soft Keys",
            "action:fm.preset:0:soft_keys",
            "key:instruments.*.fm.ratio",
        ),
        (
            "pluck",
            "Nylon",
            "action:pluck.preset:0:nylon",
            "key:instruments.*.pluck.filter.type",
        ),
        (
            "sampler",
            "SDB Kit",
            "action:sample.kit:0:sdbkit",
            "key:instruments.*.sample.selectedSlot",
        ),
        (
            "drum",
            "Heavy",
            "action:drum.kit:0:heavy",
            "key:instruments.*.drum.voice",
        ),
    ] {
        let instruments = [instrument(InstrumentType::from_wire_name(kind).unwrap())];
        let mut cfg = config();
        cfg.instruments = &instruments;
        let menu = NativeMenuModel::new(cfg);
        let targets = menu.help_targets();
        let action = targets
            .iter()
            .find(|target| target.key == help_key && target.path.ends_with(&format!(" > {label}")))
            .expect("factory action target");
        let help =
            crate::native_help::resolve_native_help_entry(action).expect("factory action help");
        if kind == "sampler" {
            assert_eq!(help.key, "action:sample.kit:*");
            assert!(format!("{} {}", help.line1, help.line2).contains("Cancel"));
        } else {
            assert_eq!(help.key, help_key.replace(":0:", ":*:"));
            assert_eq!(help.title, label);
        }
        let group_path = action.path.rsplit_once(" > ").unwrap().0;
        let target = targets
            .iter()
            .find(|target| target.path == group_path && target.kind == "group")
            .expect("factory group help target");
        let entry =
            crate::native_help::resolve_native_help_entry(target).expect("factory group help");
        assert_eq!(
            entry.path,
            group_path.replace("Instrument 1", "Instrument *")
        );
        let selector = targets
            .iter()
            .find(|target| target.key == selector)
            .expect("type selector help target");
        let selector_help =
            crate::native_help::resolve_native_help_entry(selector).expect("type selector help");
        assert_eq!(selector_help.kind, "enum");
    }
}

#[test]
fn sampler_kit_precedes_unchanged_sample_rows_with_or_without_velocity_levels() {
    for enabled in [false, true] {
        let mut instruments = [instrument(InstrumentType::Sampler)];
        instruments[0].sample_velocity_levels_enabled = enabled;
        let mut cfg = config();
        cfg.instruments = &instruments;
        let menu = NativeMenuModel::new(cfg);
        let sampler = &menu.root.children[2].children[0].children[3];
        let labels = |item: &NativeMenuItem| {
            item.children
                .iter()
                .map(|item| item.label.clone())
                .collect::<Vec<_>>()
        };
        let mut expected = vec!["Kit", "Sample Slot", "Edit", "Pad Tune", "Pad Fine"];
        if enabled {
            expected.push("Pad Level");
        }
        expected.extend([
            "Assign",
            "Tune",
            "Follow Transp.",
            "Follow Pitch",
            "Filter",
            "Level",
            "Amp Env",
            "Filter Env",
            "Load Defaults",
        ]);
        assert_eq!(labels(sampler), expected);
        assert_eq!(
            labels(&sampler.children[2]),
            ["S1: (empty)", "S1 Browse", "Start", "Loop"]
        );
        let level_row = expected.iter().position(|label| *label == "Level").unwrap();
        let level = &sampler.children[level_row];
        assert_eq!(
            labels(level),
            [
                "Gain",
                "Vel Sens",
                "Base Vel",
                "Vel Levels",
                "Vel Scale",
                "Vel Curve"
            ]
        );
        let mut levels = vec!["Enabled"];
        if enabled {
            levels.extend(["High", "Medium", "Low"]);
        }
        assert_eq!(labels(&level.children[3]), levels);
    }
}

#[test]
fn drum_level_is_selected_after_eleven_body_rows_without_losing_scroll() {
    let instruments = [instrument(InstrumentType::Drum)];
    let mut cfg = config();
    cfg.instruments = &instruments;
    let mut menu = NativeMenuModel::new(cfg);
    assert!(menu.focus_item_key("instruments.0.type"));
    assert!(menu.focus_current_group_label("Drum"));
    assert_eq!(menu.press(), Some(NativeMenuPressResult::EnteredGroup));
    assert_eq!(menu.snapshot().scroll.as_ref().unwrap().total_rows, 14);
    menu.turn(11);
    let snapshot = menu.snapshot();
    assert_eq!(menu.current_item().label, "Level");
    assert_eq!(snapshot.lines.len(), 8);
    assert!(snapshot.lines[snapshot.selected_row.unwrap()].starts_with("  Level"));
    assert!(snapshot.scroll.as_ref().unwrap().scroll_offset > 0);
    assert_eq!(snapshot.scroll.as_ref().unwrap().total_rows, 14);
    assert_eq!(menu.press(), Some(NativeMenuPressResult::EnteredGroup));
    assert_eq!(
        menu.current_siblings()
            .iter()
            .map(|row| row.label.as_str())
            .collect::<Vec<_>>(),
        [
            "Gain",
            "Vel Sens",
            "Base Vel",
            "Vel Levels",
            "Vel Scale",
            "Vel Curve"
        ]
    );
}
