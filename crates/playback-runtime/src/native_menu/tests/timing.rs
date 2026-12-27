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
    link.scan_mode = ScanMode::Scanning;
    link.scan_unit = "invalid".into();
    let mut config = config();
    config.link_layers[0] = std::borrow::Cow::Borrowed(&link);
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

/// Every bus FX row, in each of its timing modes, fits its label and its widest value in the 18
/// columns a value row has, so no label clips: "Release Note 1/32T" is exactly 18.
#[test]
pub(crate) fn every_bus_fx_row_fits_its_label_and_widest_value() {
    use crate::native_menu::format::format_item_row;
    use crate::native_runner::timing_rows::{timing_groups, TimingSection};
    for fx_type in crate::native_menu::options::FX_BUS_SLOT_OPTIONS {
        let modes: Vec<_> = timing_groups(TimingSection::Fx, fx_type)
            .map(|group| group.mode)
            .collect();
        for mode in [0, 1] {
            let params = serde_json::Value::Object(
                modes
                    .iter()
                    .map(|key| ((*key).to_string(), serde_json::json!(mode)))
                    .collect(),
            );
            let prefix = format!("mixer.buses.0.slot1.{fx_type}");
            for item in super::super::fx_params::fx_param_items(fx_type, &prefix, &params, Some(0))
            {
                for value in super::row_width::shown_values(&item) {
                    let shown = NativeMenuItem {
                        value,
                        ..item.clone()
                    };
                    let Some(row) = format_item_row(&shown, false, false).1 else {
                        continue;
                    };
                    let width = row.label.chars().count() + 1 + row.value.chars().count();
                    assert!(width <= 18, "{fx_type}: {} {}", row.label, row.value);
                }
            }
        }
    }
}
