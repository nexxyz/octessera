use super::*;
use crate::native_runner::ScanMode;

fn layer_item(menu: &NativeMenuModel, index: usize) -> &NativeMenuItem {
    let prefix = format!("L{}:", index + 1);
    menu.root.children[1]
        .children
        .iter()
        .find(|item| item.label.starts_with(&prefix))
        .expect("layer group")
}

#[test]
pub(crate) fn link_spec_rows_include_probability_mapping_and_axis_controls() {
    let menu = NativeMenuModel::new(config());
    let layer = layer_item(&menu, 0);
    let trigger_prob = layer
        .children
        .iter()
        .find(|item| item.label == "Trigger Prob.")
        .expect("trigger probability group");
    assert!(trigger_prob
        .children
        .iter()
        .any(|item| item.label == "Assign"));
    let events = layer
        .children
        .iter()
        .find(|item| item.label == "Events")
        .expect("events group");
    let labels = events
        .children
        .iter()
        .map(|item| item.label.as_str())
        .collect::<Vec<_>>();
    assert_eq!(
        labels,
        [
            "Note Preview",
            "Live Inst",
            "On Inst",
            "On Trig",
            "Hold Inst",
            "Hold Trig",
            "Off Inst",
            "Off Trig"
        ]
    );
    let stamps = layer
        .children
        .iter()
        .find(|item| item.label == "Delay Stamps")
        .expect("delay stamps group");
    let stamp_labels = stamps
        .children
        .iter()
        .map(|item| item.label.as_str())
        .collect::<Vec<_>>();
    assert_eq!(
        stamp_labels,
        [
            "Stamp 1  d0",
            "Stamp 2  d0",
            "Stamp 3  d0",
            "Stamp 4  d0",
            "Assign"
        ]
    );
    for (index, stamp) in stamps.children[..4].iter().enumerate() {
        let rows = stamp
            .children
            .iter()
            .map(|item| (item.label.as_str(), item.key.clone().unwrap()))
            .collect::<Vec<_>>();
        let key = |field| format!("layers.0.link.delayStamps.{index}.{field}");
        assert_eq!(
            rows,
            [("Delay", key("delay")), ("Retrig", key("retriggerCount")),]
        );
    }
    let note_mapping = layer
        .children
        .iter()
        .find(|item| item.label == "Note Mapping")
        .expect("note mapping group");
    let scale = note_mapping
        .children
        .iter()
        .find(|item| item.label == "Scale")
        .expect("note set row");
    assert!(
        matches!(&scale.value, NativeMenuValue::Enum { options, .. } if options.contains(&"harmonic_minor".to_string()) && options.contains(&"major_pentatonic".to_string()))
    );
    let rows = note_mapping
        .children
        .iter()
        .map(|item| (item.label.as_str(), item.key.as_deref().unwrap()))
        .collect::<Vec<_>>();
    let key = |field| format!("layers.0.link.pitch.{field}");
    assert_eq!(
        rows,
        [
            ("Mode", key("mode").as_str()),
            ("Scale", &key("scale")),
            ("Root", &key("root")),
            ("1st Note", &key("startingNote")),
            ("X Steps", &key("xSteps")),
            ("Y Steps", &key("ySteps")),
            ("X Restart", &key("xRestartEachSection")),
            ("Y Restart", &key("yRestartEachSection")),
            ("Low Note", &key("lowestNote")),
            ("High Note", &key("highestNote")),
            ("Out of Range", &key("outOfRange")),
        ]
    );
    let x_axis = layer
        .children
        .iter()
        .find(|item| item.label == "X Axis")
        .expect("x axis group");
    let labels = x_axis
        .children
        .iter()
        .map(|item| item.label.as_str())
        .collect::<Vec<_>>();
    assert_eq!(
        labels,
        vec![
            "Velocity",
            "Filter Cutoff",
            "Filter Res",
            "Bend",
            "Slot 1: (none)",
            "Slot 1 Invert",
            "Slot 2: (none)",
            "Slot 2 Invert"
        ]
    );
    assert!(contains_set_binding(
        &menu.item_for_key("param:0:x:0").unwrap(),
        "param:0:x:0",
        "layers.0.link.triggerProbabilityHighPct"
    ));

    assert!(layer.children.iter().any(|item| item.label == "Y Axis"));
    assert!(contains_set_binding(
        &menu.item_for_key("param:0:y:0").unwrap(),
        "param:0:y:0",
        "layers.0.link.triggerProbabilityHighPct"
    ));
}

#[test]
pub(crate) fn conditional_rows_follow_scan_lane_and_sampler_state() {
    let menu = NativeMenuModel::new(config());
    let layer = layer_item(&menu, 0);
    let scanning = layer
        .children
        .iter()
        .find(|item| item.label == "Scanning")
        .expect("scanning group");
    assert_eq!(scanning.children.len(), 1);
    assert_eq!(scanning.children[0].label, "Scan Mode");
    let x_axis = layer
        .children
        .iter()
        .find(|item| item.label == "X Axis")
        .expect("x axis group");
    let velocity = x_axis
        .children
        .iter()
        .find(|item| item.label == "Velocity")
        .expect("velocity group");
    assert_eq!(velocity.children.len(), 1);
    assert_eq!(velocity.children[0].label, "Enabled");

    let mut link = link_layer();
    link.scan_mode = ScanMode::Scanning;
    link.x.velocity.enabled = true;
    let instruments = [instrument(InstrumentType::Sampler)];
    let mut cfg = config();
    cfg.link_layers[0] = &link;
    cfg.instruments = &instruments;
    let menu = NativeMenuModel::new(cfg);
    let layer = layer_item(&menu, 0);
    let scanning = layer
        .children
        .iter()
        .find(|item| item.label == "Scanning")
        .expect("scanning group");
    let scan_unit = scanning
        .children
        .iter()
        .find(|item| item.label == "Scan Unit")
        .expect("scan unit row");
    assert!(matches!(
        &scan_unit.value,
        NativeMenuValue::Enum { options, .. }
            if options.contains(&"1/32".to_string()) && options.contains(&"1/16T".to_string())
    ));
    assert!(scanning
        .children
        .iter()
        .any(|item| item.label == "Scan Axis"));
    let x_axis = layer
        .children
        .iter()
        .find(|item| item.label == "X Axis")
        .expect("x axis group");
    let velocity = x_axis
        .children
        .iter()
        .find(|item| item.label == "Velocity")
        .expect("velocity group");
    assert!(velocity.children.iter().any(|item| item.label == "Curve"));
    let sampler = menu.root.children[2].children[0]
        .children
        .iter()
        .find(|item| item.label == "Sampler")
        .expect("sampler group");
    assert!(!sampler
        .children
        .iter()
        .any(|item| item.label == "Velocity Levels"
            && !matches!(item.value, NativeMenuValue::Bool { .. })));
}

#[test]
pub(crate) fn note_set_menu_uses_canonical_scale_ids_and_compact_display_labels() {
    let mut link = link_layer();
    link.scale = "major_pentatonic".into();
    let mut config = config();
    config.link_layers[0] = &link;
    let mut menu = NativeMenuModel::new(config);
    assert!(menu.focus_item_key("layers.0.link.pitch.scale"));
    let scale = menu.current_item().clone();
    let NativeMenuValue::Enum { options, .. } = scale.value else {
        panic!("scale should be enum");
    };
    assert!(options.contains(&"major_pentatonic".to_string()));
    assert!(options.contains(&"minor_pentatonic".to_string()));
    let snapshot = menu.snapshot();
    assert!(snapshot.lines.iter().any(|line| line.contains("Maj Pent")));
}

#[test]
pub(crate) fn pitch_note_params_use_canonical_note_name_display() {
    let mut menu = NativeMenuModel::new(config());
    assert!(menu.focus_item_key("layers.0.link.pitch.lowestNote"));
    let lowest = menu.snapshot();
    assert!(lowest
        .lines
        .iter()
        .any(|line| line.starts_with("  ") && line.contains("C1 (24)")));
    assert!(menu.focus_item_key("layers.0.link.pitch.highestNote"));
    let highest = menu.snapshot();
    assert!(highest
        .lines
        .iter()
        .any(|line| line.starts_with("  ") && line.contains("C6 (84)")));
    assert!(menu.focus_item_key("layers.0.link.pitch.startingNote"));
    let starting = menu.snapshot();
    assert!(starting
        .lines
        .iter()
        .any(|line| line.starts_with("  ") && line.contains("C4 (60)")));
}

#[test]
pub(crate) fn link_instrument_targets_show_the_full_name_only_on_the_selected_row() {
    let mut config = config();
    config.instrument_labels[0] = "I1: An Instrument Name Longer Than One OLED Line".into();
    let mut menu = NativeMenuModel::new(config);
    let key = "layers.0.link.mapping.activate.slot";
    assert!(menu.focus_item_key(key));

    let selected = menu.snapshot();
    let row = selected.selected_row.expect("selected row");
    assert_eq!(selected.line_keys[row].as_deref(), Some(key));
    let parts = selected.rows[row].as_ref().expect("row parts");
    assert_eq!(parts.label, "On Inst");
    assert_eq!(
        parts.value,
        "I1: An Instrument Name Longer Than One OLED Line"
    );
    assert_eq!(
        selected.full_lines[row].as_deref(),
        Some("  On Inst I1: An Instrument Name Longer Than One OLED Line")
    );
    assert!(selected.lines.len() <= 8);

    menu.state.editing = true;
    let editing = menu.snapshot();
    assert_eq!(editing.selected_row, Some(row));
    assert_eq!(editing.lines.len(), selected.lines.len());
    assert_eq!(editing.rows[row], selected.rows[row]);
    assert_eq!(editing.full_lines[row], selected.full_lines[row]);

    let item = menu.current_item();
    let (line, parts) = super::format::format_item_row(item, false, false);
    assert_eq!(line, "  On Inst I1");
    assert_eq!(parts.expect("row parts").value, "I1");
}

#[test]
pub(crate) fn link_named_selectors_outside_instrument_targets_keep_their_display() {
    let mut menu = NativeMenuModel::new(config());
    assert!(menu.focus_item_key("layers.0.link.pitch.scale"));
    let snapshot = menu.snapshot();
    let row = snapshot.selected_row.expect("selected row");
    let parts = snapshot.rows[row].as_ref().expect("row parts");
    assert_eq!(parts.kind, NativeMenuRowKind::Picker);
    assert_eq!(parts.label, "Scale");
    assert!(!parts.value.contains(':'));
}

#[test]
pub(crate) fn link_event_instrument_targets_keep_item_specific_headings() {
    let mut menu = NativeMenuModel::new(config());
    for (key, heading) in [
        ("layers.0.link.mapping.activate.slot", "On Inst"),
        ("layers.0.link.mapping.stable.slot", "Hold Inst"),
        ("layers.0.link.mapping.deactivate.slot", "Off Inst"),
    ] {
        assert!(menu.focus_item_key(key));
        let snapshot = menu.snapshot();
        let row = snapshot.selected_row.expect("selected row");
        let parts = snapshot.rows[row].as_ref().expect("row parts");
        assert_eq!(parts.label, heading);
        assert_eq!(parts.value, "I1: Synth");
    }
}

#[test]
pub(crate) fn event_section_rows_fit_one_page() {
    let mut menu = NativeMenuModel::new(config());
    assert!(menu.focus_item_key("layers.0.link.notePreview"));
    let events = menu.snapshot();
    assert_eq!(events.lines.len(), 8);
    assert!(events
        .scroll
        .is_none_or(|scroll| scroll.total_rows <= scroll.visible_rows));

    assert!(menu.focus_item_key("layers.0.link.mapping.deactivate.slot"));
    let selected = menu.snapshot();
    let row = selected.selected_row.expect("selected row");
    assert_eq!(row, 6);
    assert_eq!(
        selected.full_lines[row].as_deref(),
        Some("  Off Inst I1: Synth")
    );
}

#[test]
pub(crate) fn link_binding_picker_mirrors_the_link_menu_with_every_row_shown() {
    let groups = super::super::binding_picker::parameter_tree_groups("xy:x", &config());
    let link = groups
        .iter()
        .find(|group| group.key.as_deref() == Some("binding.group.link"))
        .expect("Link picker group");
    let labels_to = |key: &str| {
        let mut path = Vec::new();
        assert!(
            super::super::model_search::find_item_path_by_key(link, key, &mut path),
            "{key}"
        );
        let mut node = link;
        path.iter()
            .map(|index| {
                node = &node.children[*index];
                node.label.clone()
            })
            .collect::<Vec<_>>()
    };

    assert_eq!(
        labels_to("xy:x.layers.0.link.triggerProbabilityLowPct")[1..],
        ["Trigger Prob.", "Low Prob"]
    );
    assert_eq!(
        labels_to("xy:x.layers.0.link.scanLanes")[1..],
        ["Scanning", "Lanes"]
    );
    assert_eq!(
        labels_to("xy:x.layers.0.link.y.velocity.curve")[1..],
        ["Y Axis", "Velocity", "Curve"]
    );
    assert_eq!(
        labels_to("xy:x.layers.0.link.arp.octaveSpread")[1..],
        ["Arp", "Octaves"]
    );
    assert_eq!(
        labels_to("xy:x.layers.0.link.delayStamps.1.retriggerCount")[1..],
        ["Delay Stamps", "Stamp 2  d0", "S2 Retrig"]
    );
    assert_eq!(
        labels_to("xy:x.layers.0.link.delayStamps.3.delay")[1..],
        ["Delay Stamps", "Stamp 4  d0", "S4 Delay"]
    );
}
