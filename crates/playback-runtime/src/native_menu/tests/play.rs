use super::*;

fn play_page<'a>(menu: &'a NativeMenuModel, label: &str) -> &'a NativeMenuItem {
    menu.root.children[3]
        .children
        .iter()
        .find(|item| item.label == label)
        .unwrap()
}

#[test]
pub(crate) fn play_spec_rows_show_only_selected_play_page_controls() {
    let menu = NativeMenuModel::new(config());
    let play = &menu.root.children[3];
    let labels = play
        .children
        .iter()
        .map(|item| item.label.as_str())
        .collect::<Vec<_>>();
    assert_eq!(
        labels,
        vec![
            "Mix",
            "Pan",
            "Route",
            "Tempo",
            "LFO",
            "Faders",
            "FX",
            "XY",
            "Transpose",
            "Rate",
            "Trigger Gate",
            "Recording"
        ]
    );
    let sense = &menu.root.children[1];
    assert_eq!(sense.children[8].label, "BPM");
    assert_eq!(sense.children[9].label, "Swing A");
    assert_eq!(sense.children[10].label, "Swing B");
    let bpm = sense
        .children
        .iter()
        .find(|item| item.label == "BPM")
        .unwrap();
    assert!(matches!(
        bpm.value,
        NativeMenuValue::Number {
            min: 40,
            max: 240,
            step: 1,
            ..
        }
    ));
    let swing = sense
        .children
        .iter()
        .find(|item| item.label == "Swing A")
        .unwrap();
    assert!(matches!(
        swing.value,
        NativeMenuValue::Number {
            value: 4,
            min: 1,
            max: 7,
            step: 1,
            ..
        }
    ));

    let fx_config = config();
    let fx_menu = NativeMenuModel::new(fx_config);
    let fx_labels = fx_menu.root.children[3]
        .children
        .iter()
        .map(|item| item.label.as_str())
        .collect::<Vec<_>>();
    assert_eq!(
        fx_labels,
        vec![
            "Mix",
            "Pan",
            "Route",
            "Tempo",
            "LFO",
            "Faders",
            "FX",
            "XY",
            "Transpose",
            "Rate",
            "Trigger Gate",
            "Recording"
        ]
    );
    let fx_labels = play_page(&fx_menu, "FX")
        .children
        .iter()
        .map(|item| item.label.as_str())
        .collect::<Vec<_>>();
    assert!(fx_labels.contains(&"FX Type"));
    assert!(fx_labels.contains(&"Insert"));

    let trigger_gate_config = config();
    let trigger_gate_menu = NativeMenuModel::new(trigger_gate_config);
    let trigger_gate_labels = trigger_gate_menu.root.children[3]
        .children
        .iter()
        .map(|item| item.label.as_str())
        .collect::<Vec<_>>();
    assert_eq!(
        trigger_gate_labels,
        vec![
            "Mix",
            "Pan",
            "Route",
            "Tempo",
            "LFO",
            "Faders",
            "FX",
            "XY",
            "Transpose",
            "Rate",
            "Trigger Gate",
            "Recording"
        ]
    );
}

#[test]
pub(crate) fn xy_menu_orders_and_formats_smoothing() {
    let config = config();
    let mut menu = NativeMenuModel::new(config);
    let xy = play_page(&menu, "XY");
    let labels = xy
        .children
        .iter()
        .map(|item| item.label.as_str())
        .collect::<Vec<_>>();
    assert_eq!(
        labels,
        vec![
            "X Axis: (none)",
            "Invert X",
            "Y Axis: (none)",
            "Invert Y",
            "Glide",
            "Release",
        ]
    );
    let smoothing = menu.item_for_key("play.xy.smoothingMs").unwrap();
    assert!(matches!(
        smoothing.value,
        NativeMenuValue::Number {
            value: 80,
            min: 0,
            max: 5000,
            ..
        }
    ));
    assert!(menu.focus_item_key("play.xy.smoothingMs"));
    menu.set_number_value_for_key("play.xy.smoothingMs", 0);
    assert_eq!(
        menu.snapshot()
            .full_lines
            .iter()
            .flatten()
            .find(|line| line.contains("Glide"))
            .map(String::as_str),
        Some("  Glide Off")
    );
    menu.set_number_value_for_key("play.xy.smoothingMs", 120);
    assert_eq!(
        menu.snapshot()
            .full_lines
            .iter()
            .flatten()
            .find(|line| line.contains("Glide"))
            .map(String::as_str),
        Some("  Glide 120ms")
    );
}

#[test]
pub(crate) fn play_fx_page_is_flat_and_shows_selected_type_params() {
    let mut config = config();
    config.play_fx_type = "stutter".into();
    config
        .play_fx_params
        .insert("rateHz".into(), serde_json::json!(12));
    let mut menu = NativeMenuModel::new(config);
    menu.open_labels(&["Play", "FX"]);
    let _snapshot = menu.snapshot();
    assert!(menu
        .current_siblings()
        .iter()
        .any(|item| item.label == "FX Type"));
    assert!(menu
        .current_siblings()
        .iter()
        .any(|item| item.label == "Rate"));
    assert!(menu
        .current_siblings()
        .iter()
        .any(|item| item.label == "Rate"
            && matches!(item.value, NativeMenuValue::Number { value: 12, .. })));
    assert!(menu
        .current_siblings()
        .iter()
        .any(|item| item.label == "Depth"));
    assert!(!menu
        .current_siblings()
        .iter()
        .any(|item| item.label == "Stutter"));
}

#[test]
pub(crate) fn pitch_fx_page_exposes_independent_slide_rows() {
    let mut config = config();
    config.play_fx_type = "pitch_shift".into();
    let mut menu = NativeMenuModel::new(config);
    menu.open_labels(&["Play", "FX"]);
    let rows = menu.current_siblings();
    for (label, key, value) in [
        ("Slide In", "play.fx.pitch_shift.slideInMs", 120),
        ("Slide Out", "play.fx.pitch_shift.slideOutMs", 180),
    ] {
        let row = rows
            .iter()
            .find(|item| item.label == label)
            .unwrap_or_else(|| panic!("missing {label}"));
        assert_eq!(row.key.as_deref(), Some(key));
        assert!(matches!(
            row.value,
            NativeMenuValue::Number {
                value: actual,
                min: 10,
                max: 3000,
                step: 10, ..
            } if actual == value
        ));
    }
}

#[test]
pub(crate) fn play_aux_map_rows_show_the_mapped_controls() {
    let mut config = config();
    config.play_fx_type = "stutter".into();
    let menu = NativeMenuModel::new(config);
    let aux_map = play_page(&menu, "FX")
        .children
        .iter()
        .find(|item| item.label == "Aux Map")
        .expect("aux map group");
    let labels = aux_map
        .children
        .iter()
        .map(|item| item.label.as_str())
        .collect::<Vec<_>>();
    assert!(labels.contains(&"Rate"));
    assert!(labels.contains(&"Depth"));
    assert!(labels.contains(&"Assign"));
}

#[test]
pub(crate) fn parameter_picker_exposes_binding_actions_for_aux_param_and_xy_targets() {
    let menu = NativeMenuModel::new(config());
    assert!(contains_set_binding(
        &menu.browsable_root(),
        "aux:0:turn",
        "layers.0.link.triggerProbabilityHighPct"
    ));
    assert!(contains_set_binding(
        &menu.browsable_root(),
        "param:0:x:0",
        "instruments.0.mixer.volume"
    ));

    let xy_config = config();
    let xy_menu = NativeMenuModel::new(xy_config);
    assert!(contains_set_binding(
        &xy_menu.browsable_root(),
        "xy:x",
        "sound.velocityScalePct"
    ));
}

#[test]
pub(crate) fn no_parameter_picker_offers_a_system_setting() {
    fn system_keys(item: &NativeMenuItem, out: &mut Vec<String>) {
        if let NativeMenuValue::Action(NativeMenuAction::SetParamBinding { binding, .. }) =
            &item.value
        {
            if crate::native_menu::section_labels::is_system_setting_key(&binding.key) {
                out.push(binding.key.clone());
            }
        }
        for child in &item.children {
            system_keys(child, out);
        }
    }
    let mut found = Vec::new();
    for group in &NativeMenuModel::new(config()).parameter_tree {
        system_keys(group, &mut found);
    }
    assert!(found.is_empty(), "{found:?}");
}

#[test]
pub(crate) fn link_lfo_picker_only_exposes_live_safe_targets() {
    let mut fx_buses = config().fx_buses.to_vec();
    fx_buses[0].slots[0].fx_type = "delay".into();
    fx_buses[0].slots[0].params =
        serde_json::json!({ "feedback": 0.35, "timeMs": 250, "mixPct": 35 });
    let mut cfg = config();
    cfg.fx_buses = &fx_buses;
    let menu = NativeMenuModel::new(cfg);
    let target = "linkLfos.0.target";

    assert!(contains_set_binding(
        &menu.browsable_root(),
        target,
        "instruments.0.mixer.volume"
    ));
    assert!(contains_set_binding(
        &menu.browsable_root(),
        target,
        "mixer.buses.0.volume"
    ));
    assert!(contains_set_binding(
        &menu.browsable_root(),
        target,
        "mixer.buses.0.slot1.delay.feedback"
    ));
    assert!(!contains_set_binding(
        &menu.browsable_root(),
        target,
        "layers.0.link.triggerProbabilityHighPct"
    ));
    assert!(!contains_set_binding(
        &menu.browsable_root(),
        target,
        "mixer.buses.0.slot1.delay.timeMs"
    ));
    assert!(contains_set_binding(
        &menu.browsable_root(),
        target,
        "instruments.0.synth.filter.cutoffHz"
    ));
}

#[test]
pub(crate) fn parameter_picker_includes_behavior_link_fx_and_global_fx_families() {
    let mut fx_buses = config().fx_buses.to_vec();
    let mut global_fx_slots = config().global_fx_slots.to_vec();
    let mut global_fx_params = config().global_fx_params.to_vec();
    fx_buses[0].slots[0].fx_type = "delay".into();
    fx_buses[0].slots[0].params =
        serde_json::json!({ "feedback": 0.35, "timeMs": 250, "mixPct": 35 });
    global_fx_slots[0] = "vinyl".into();
    global_fx_params[0] = serde_json::json!({ "cracklePct": 8, "saturationPct": 15, "warpDepthPct": 5, "mixPct": 100 });
    let mut cfg = config();
    cfg.fx_buses = &fx_buses;
    cfg.global_fx_slots = &global_fx_slots;
    cfg.global_fx_params = &global_fx_params;
    cfg.play_fx_type = "stutter".into();
    let menu = NativeMenuModel::new(cfg);

    assert!(contains_set_binding(
        &menu.browsable_root(),
        "xy:x",
        "layers.0.build.life.randomTickInterval"
    ));
    assert!(contains_set_binding(
        &menu.browsable_root(),
        "xy:x",
        "layers.1.build.life.randomTickInterval"
    ));
    assert!(contains_set_binding(
        &menu.browsable_root(),
        "xy:x",
        "layers.0.link.scanMode"
    ));
    assert!(contains_set_binding(
        &menu.browsable_root(),
        "xy:x",
        "instruments.0.synth.filter.cutoffHz"
    ));
    assert!(contains_set_binding(
        &menu.browsable_root(),
        "xy:x",
        "mixer.buses.0.slot1.delay.feedback"
    ));
    assert!(contains_set_binding(
        &menu.browsable_root(),
        "xy:x",
        "mixer.master.slots.0.vinyl.cracklePct"
    ));
    assert!(contains_set_binding(
        &menu.browsable_root(),
        "xy:x",
        "play.fx.stutter.rateHz"
    ));
}

#[test]
pub(crate) fn aux_click_picker_exposes_assignable_actions() {
    let menu = NativeMenuModel::new(config());
    assert!(contains_aux_click_action(
        &menu.browsable_root(),
        0,
        &PlatformAction::SampleAssign {
            instrument_slot: 0,
            sample_slot: 0,
        }
    ));
    assert!(contains_aux_click_action(
        &menu.browsable_root(),
        0,
        &PlatformAction::PlayFxMap
    ));
    assert!(contains_aux_click_reset(&menu.browsable_root(), 0));
    for action in [
        PlatformAction::RecordingStartAudio,
        PlatformAction::RecordingStartAudioOled,
        PlatformAction::RecordingStop,
    ] {
        assert!(!crate::native_menu::section_labels::is_system_action(
            &action
        ));
        assert!(contains_aux_click_action(
            &menu.browsable_root(),
            0,
            &action
        ));
    }
}

#[test]
fn a_picker_entry_lookup_matches_the_entry_in_the_opened_picker() {
    let menu = NativeMenuModel::new(config());
    let root = menu.browsable_root();
    for target in ["aux:0:turn", "param:0:x:0", "linkLfos.0.target"] {
        let picker = find_item_by_key(&root, target).expect(target);
        let mut entries = Vec::new();
        collect_set_bindings(picker, &mut entries);
        assert!(entries.len() > 10, "{target}");
        for entry in entries {
            let key = entry.key.as_deref().expect("entry key");
            assert_eq!(menu.item_for_key(key).as_ref(), Some(entry), "{key}");
        }
    }
}

fn collect_set_bindings<'a>(node: &'a NativeMenuItem, entries: &mut Vec<&'a NativeMenuItem>) {
    if matches!(
        node.value,
        NativeMenuValue::Action(NativeMenuAction::SetParamBinding { .. })
    ) && node
        .key
        .as_deref()
        .is_some_and(|key| !key.ends_with(".current"))
    {
        entries.push(node);
    }
    for child in &node.children {
        collect_set_bindings(child, entries);
    }
}

#[test]
pub(crate) fn play_fx_rows_show_short_type_names_and_note_values() {
    use crate::native_menu::format_values::format_display_value;
    for (fx_type, shown) in [
        ("trance_gate", "Gate"),
        ("dub_throw", "Dub"),
        ("tape_stop", "Tape Stop"),
        ("hp_riser", "HP Riser"),
        ("filter_sweep", "Filter Sweep"),
    ] {
        assert_eq!(format_display_value(Some("play.fx.type"), fx_type), shown);
    }
    for (index, note) in [(0, "1/32T"), (3, "1/16"), (7, "1/4"), (9, "1/2")] {
        assert_eq!(
            format_display_value(Some("play.fx.trance_gate.rateNote"), index),
            note
        );
        assert_eq!(
            format_display_value(Some("play.fx.dub_throw.delayNote"), index),
            note
        );
    }
}

/// Every Play FX row shows its label and its widest value unclipped, each note row at every note
/// value it offers.
#[test]
fn every_play_fx_row_fits_its_label_and_widest_value() {
    use crate::native_runner::play_fx::config::{play_fx_param_specs, play_fx_types};
    for fx_type in play_fx_types() {
        for spec in play_fx_param_specs(fx_type) {
            let key = format!("play.fx.{fx_type}.{}", spec.key);
            for value in spec.min..=spec.max {
                let shown =
                    crate::native_menu::format_values::format_display_value(Some(&key), value);
                let line = format!("{} {shown}", spec.label);
                assert!(line.chars().count() <= 18, "{key}: {line:?} clips");
            }
        }
    }
}
