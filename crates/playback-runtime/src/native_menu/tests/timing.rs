use super::*;
use crate::native_runner::ScanMode;

fn selected_option(root: &NativeMenuItem, key: &str) -> String {
    let item = find_item_by_key(root, key).expect("timing menu item");
    let NativeMenuValue::Enum { options, selected } = &item.value else {
        panic!("timing menu item should be an enum");
    };
    options[*selected].clone()
}

fn item_with_label<'a>(item: &'a NativeMenuItem, label: &str) -> Option<&'a NativeMenuItem> {
    if item.label == label {
        return Some(item);
    }
    item.children
        .iter()
        .find_map(|child| item_with_label(child, label))
}

#[test]
pub(crate) fn invalid_timing_menu_labels_use_the_canonical_default() {
    let mut link = link_layer();
    let mut fx_buses = config().fx_buses.to_vec();
    link.scan_mode = ScanMode::Scanning;
    link.scan_unit = "invalid".into();
    fx_buses[0].slots[0].fx_type = "delay".into();
    fx_buses[0].slots[0].params = serde_json::json!({
        "timeMode": "note",
        "timeMs": 250,
        "timeNote": "invalid",
        "feedback": 0.35,
        "mixPct": 35
    });
    let mut config = config();
    config.link_layers[0] = &link;
    config.fx_buses = &fx_buses;
    config.link_lfos[0].period = "invalid".into();

    let root = NativeMenuModel::new(config).root;

    assert_eq!(
        selected_option(&root, "linkLfos.0.period"),
        crate::timing_units::DEFAULT_NOTE_UNIT
    );
    assert_eq!(
        selected_option(&root, "layers.0.link.scanUnit"),
        crate::timing_units::DEFAULT_NOTE_UNIT
    );
    assert_eq!(
        selected_option(&root, "mixer.buses.0.slot1.params.timeNote"),
        crate::timing_units::DEFAULT_NOTE_UNIT
    );
}

#[test]
pub(crate) fn scan_unit_binding_keeps_the_canonical_note_option_order() {
    let root = NativeMenuModel::new(config()).browsable_root();
    let scan_unit = item_with_label(&root, "Scan Unit").expect("scan unit binding");
    let NativeMenuValue::Action(NativeMenuAction::SetParamBinding { binding, .. }) =
        &scan_unit.value
    else {
        panic!("scan unit binding should be an action");
    };
    assert_eq!(
        binding.options,
        crate::timing_units::NOTE_UNIT_OPTIONS
            .iter()
            .map(|option| (*option).to_string())
            .collect::<Vec<_>>()
    );
}
