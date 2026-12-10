use super::*;

#[test]
pub(crate) fn presets_load_back_returns_to_its_row() {
    let mut cfg = config();
    cfg.preset_names = vec!["One".into(), "Two".into()];
    let mut menu = NativeMenuModel::new(cfg);

    assert!(menu.focus_item_key("preset.load"));
    assert!(matches!(
        menu.press(),
        Some(NativeMenuPressResult::EnteredGroup)
    ));
    assert_eq!(menu.current_label(), Some("One"));
    menu.back();
    assert_eq!(menu.current_label(), Some("Load"));
}

#[test]
pub(crate) fn preset_catalog_update_preserves_selection_and_refreshes_only_named_groups() {
    let mut cfg = config();
    cfg.preset_names = vec!["Alpha".into(), "Beta".into()];
    cfg.preset_rename_source = Some("Alpha".into());
    cfg.preset_rename_source = Some("Alpha".into());
    let mut menu = NativeMenuModel::new(cfg);
    assert!(menu.focus_item_key("preset.load"));
    assert!(matches!(
        menu.press(),
        Some(NativeMenuPressResult::EnteredGroup)
    ));
    menu.turn(1);
    assert_eq!(menu.current_label(), Some("Beta"));

    menu.update_preset_catalog(&["Beta".into(), "Gamma".into()], "Draft", Some("Beta"));

    assert_eq!(menu.current_label(), Some("Beta"));
    assert!(menu.path_label().contains("Presets/Load"));
    assert!(menu.item_for_key("masterVolume").is_some());
    for key in ["preset.library.saveAs", "preset.library.rename"] {
        let group = menu.item_for_key(key).unwrap();
        let name_row = group
            .children
            .iter()
            .find(|child| child.key.as_deref() == Some("system.draftName"))
            .unwrap();
        assert!(matches!(
            &name_row.value,
            NativeMenuValue::Text { value, .. } if value == "Draft"
        ));
    }
    for key in [
        "preset.load",
        "preset.library.delete",
        "preset.library.rename",
    ] {
        let item = menu.item_for_key(key).unwrap();
        assert_eq!(
            item.children
                .iter()
                .filter(|child| child.label == "Beta" || child.label == "Gamma")
                .count(),
            2
        );
    }

    menu.update_preset_catalog(&["Gamma".into()], "Draft", None);
    assert_eq!(menu.current_label(), Some("Gamma"));
    assert!(menu.item_for_key("preset.load.Beta").is_none());
}

#[test]
pub(crate) fn static_navigation_memory_ignores_dynamic_preset_lists() {
    let mut cfg = config();
    cfg.preset_names = vec!["One".into(), "Two".into()];
    let mut menu = NativeMenuModel::new(cfg);
    menu.open_labels(&["System", "Presets", "Load"]);
    menu.select_label("Two");
    assert_eq!(menu.current_label(), Some("Two"));
    menu.back();
    assert_eq!(menu.current_label(), Some("Load"));

    let _ = menu.press();
    assert_eq!(menu.current_label(), Some("One"));
}

#[test]
pub(crate) fn static_navigation_memory_does_not_affect_focus_item_key() {
    let mut menu = NativeMenuModel::new(config());
    menu.open_labels(&["System", "Controls"]);
    menu.select_label("Manual Hints");
    menu.back();
    let _ = menu.press();
    assert_eq!(menu.current_label(), Some("Manual Hints"));

    assert!(menu.focus_item_key("masterVolume"));
    assert_eq!(menu.current_key(), Some("masterVolume"));
    assert_eq!(menu.current_label(), Some("Master Vol"));
}

#[test]
pub(crate) fn entering_build_selects_active_layer_row() {
    let mut menu = NativeMenuModel::new(NativeMenuConfig {
        active_layer_index: 2,
        ..config()
    });
    let _ = menu.press();
    menu.select_label("L3: life");
    let snapshot = menu.snapshot();
    assert_eq!(snapshot.path, "/Build");
    let selected_row = snapshot.selected_row.expect("selected row");
    assert_eq!(snapshot.lines[selected_row], "  L3: life >");
    assert_eq!(snapshot.colors[0], platform_core::palette::GREEN_RGB565);
}

#[test]
pub(crate) fn link_layer_row_renders_selected() {
    let mut menu = NativeMenuModel::new(NativeMenuConfig {
        active_layer_index: 2,
        ..config()
    });
    menu.turn(1);
    let _ = menu.press();
    let layer_index = menu
        .current_siblings()
        .iter()
        .position(|item| item.label.starts_with("L3:"))
        .expect("active layer row");
    menu.state.cursor = layer_index;
    let snapshot = menu.snapshot();
    assert_eq!(snapshot.path, "/Link");
    let selected_row = snapshot.selected_row.expect("selected row");
    assert!(snapshot.lines[selected_row].contains("L3: life"));
    assert_eq!(snapshot.colors[0], platform_core::palette::MAGENTA_RGB565);
}

#[test]
pub(crate) fn link_lists_layers_then_global_rows_and_layer_rows_are_enterable() {
    let mut menu = NativeMenuModel::new(config());
    menu.turn(1);
    let _ = menu.press();
    let snapshot = menu.snapshot();
    assert_eq!(snapshot.path, "/Link");
    assert_eq!(snapshot.lines[0], "  L1: life >");
    let labels = menu
        .current_siblings()
        .iter()
        .map(|item| item.label.as_str())
        .collect::<Vec<_>>();
    let bpm = labels.iter().position(|label| *label == "BPM").unwrap();
    assert!(labels[..bpm].iter().all(|label| label.starts_with('L')));
    assert_eq!(
        labels[bpm..],
        [
            "BPM",
            "Swing A",
            "Swing B",
            "Vel Scale",
            "Vel Curve",
            "Mappings"
        ]
    );
    assert_eq!(
        menu.current_siblings()[bpm + 5]
            .children
            .iter()
            .map(|item| item.label.as_str())
            .collect::<Vec<_>>(),
        ["Aux Mappings", "LFOs", "MIDI CC In"]
    );
    menu.select_label("BPM");
    let snapshot = menu.snapshot();
    let row = snapshot.selected_row.unwrap();
    assert_eq!(snapshot.lines[row], "  BPM 120bpm");
    assert!(snapshot.bar_values[row].is_some());
    let layer_index = menu
        .current_siblings()
        .iter()
        .position(|item| item.label.starts_with("L1:"))
        .expect("layer row");
    menu.state.cursor = layer_index;
    let _ = menu.press();
    let layer_snapshot = menu.snapshot();
    assert_eq!(layer_snapshot.path, "/L/L1: life");
    assert!(layer_snapshot
        .lines
        .iter()
        .any(|line| line == "  Scanning >"));
    assert!(layer_snapshot.lines.iter().any(|line| line == "  Events >"));
    assert!(layer_snapshot
        .lines
        .iter()
        .any(|line| line == "  Note Mapping >"));
}

#[test]
pub(crate) fn entered_root_short_paths_keep_section_colors() {
    let mut menu = root_menu_at(0);
    let _ = menu.press();
    assert_eq!(
        menu.snapshot().colors[0],
        platform_core::palette::GREEN_RGB565
    );

    let mut menu = root_menu_at(1);
    let _ = menu.press();
    assert_eq!(
        menu.snapshot().colors[0],
        platform_core::palette::MAGENTA_RGB565
    );

    let mut menu = root_menu_at(2);
    let _ = menu.press();
    assert_eq!(
        menu.snapshot().colors[0],
        platform_core::palette::BLUE_RGB565
    );

    let mut menu = root_menu_at(3);
    let _ = menu.press();
    assert_eq!(
        menu.snapshot().colors[0],
        platform_core::palette::YELLOW_RGB565
    );
}

fn root_menu_at(cursor: usize) -> NativeMenuModel {
    let mut menu = NativeMenuModel::new(config());
    menu.state.cursor = cursor;
    menu
}

#[test]
pub(crate) fn aux_mappings_follow_platform_aux_encoder_count() {
    let mut menu = NativeMenuModel::new(config());
    menu.open_labels(&["Link", "Mappings", "Aux Mappings"]);
    let snapshot = menu.snapshot();

    assert!(snapshot.lines.iter().any(|line| line.contains("Aux 1")));
    assert!(snapshot.lines.iter().any(|line| line.contains("Aux 2")));
    assert!(snapshot.lines.iter().any(|line| line.contains("Aux 3")));
    assert!(!snapshot.lines.iter().any(|line| line.contains("Aux 4")));
}

#[test]
pub(crate) fn auto_map_toggle_lives_under_system_ui_not_aux_mappings() {
    let mut menu = NativeMenuModel::new(config());
    menu.open_labels(&["Link", "Mappings", "Aux Mappings"]);
    let aux_snapshot = menu.snapshot();
    assert!(!aux_snapshot
        .lines
        .iter()
        .any(|line| line.contains("Auto Map")));

    assert!(menu.focus_item_key("auxAutoMapEnabled"));
    let ui_snapshot = menu.snapshot();
    assert!(ui_snapshot
        .lines
        .iter()
        .any(|line| line.contains("Auto Map")));
}

#[test]
pub(crate) fn snapshot_scrolls_to_keep_selected_row_visible() {
    let mut menu = NativeMenuModel::new(config());
    let _ = menu.press();
    menu.select_label("L8: life");
    let snapshot = menu.snapshot();
    assert_eq!(snapshot.path, "/Build");
    assert_eq!(snapshot.selected_row, Some(6));
    assert_eq!(
        snapshot.scroll.as_ref().map(|scroll| scroll.scroll_offset),
        Some(1)
    );
    assert_eq!(
        snapshot.scroll.as_ref().map(|scroll| scroll.total_rows),
        Some(9)
    );
    assert_eq!(
        snapshot.scroll.as_ref().map(|scroll| scroll.visible_rows),
        Some(8)
    );
    assert_eq!(snapshot.lines[6], "  L8: life >");
    assert!(!snapshot.lines.iter().any(|line| line == "  L1: life"));
}

#[test]
pub(crate) fn root_matches_current_canonical_menu_without_playback_group() {
    let menu = NativeMenuModel::new(config());
    let labels = menu
        .root
        .children
        .iter()
        .filter(|item| !item.label.is_empty())
        .map(|item| item.label.as_str())
        .collect::<Vec<_>>();
    assert_eq!(labels, vec!["Build", "Link", "Shape", "Play", "System"]);
}
