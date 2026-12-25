use super::*;

#[test]
pub(crate) fn duck_menu_exposes_canonical_parameter_ranges() {
    let mut fx_buses = config().fx_buses.to_vec();
    fx_buses[0].slots[1].params = serde_json::json!({
        "source": "I2",
        "threshold": 1.0,
        "amountPct": 100,
        "attackMs": 500,
        "releaseMs": 5000
    });
    let mut config = config();
    config.fx_buses = &fx_buses;
    let mut menu = NativeMenuModel::new(config);
    assert!(menu.focus_item_key("mixer.buses.0.slot2.duck.threshold"));

    for (label, value, min, max) in [
        ("Threshold", 100, 0, 100),
        ("Amount", 100, 0, 100),
        ("Attack", 500, 1, 500),
        ("Release", 5000, 1, 5000),
    ] {
        let item = menu
            .current_siblings()
            .iter()
            .find(|item| item.label == label)
            .unwrap_or_else(|| panic!("missing Duck menu item {label}"));
        assert!(matches!(
            item.value,
            NativeMenuValue::Number {
                value: actual,
                min: actual_min,
                max: actual_max,
                ..
            } if actual == value && actual_min == min && actual_max == max
        ));
    }
}

#[test]
pub(crate) fn duck_menu_places_source_tap_after_source_and_displays_labels() {
    let mut fx_buses = config().fx_buses.to_vec();
    fx_buses[0].slots[0].fx_type = "duck".into();
    fx_buses[0].slots[0].params = serde_json::json!({
        "source": "I2",
        "sourceTap": "post"
    });
    let mut config = config();
    config.fx_buses = &fx_buses;
    let mut menu = NativeMenuModel::new(config);

    assert!(menu.focus_item_key("mixer.buses.0.slot1.duck.sourceTap"));
    let source_index = menu
        .current_siblings()
        .iter()
        .position(|item| item.label == "Source")
        .expect("Duck Source menu item");
    let source_tap = menu
        .current_siblings()
        .get(source_index + 1)
        .expect("Duck Source Tap menu item");
    assert_eq!(source_tap.label, "Source Tap");
    assert_eq!(
        menu.value_for_key("mixer.buses.0.slot1.duck.sourceTap"),
        Some("post".into())
    );
    assert!(matches!(
        &source_tap.value,
        NativeMenuValue::Enum { options, selected }
            if options == &["pre".to_string(), "post".to_string()] && *selected == 1
    ));
    assert!(menu
        .snapshot()
        .lines
        .iter()
        .any(|line| line == "  Source Tap Post"));
}

/// The Source rows and the strings they save follow whether the FX type listens to a source.
#[test]
pub(crate) fn only_fx_types_that_listen_to_a_source_have_source_rows() {
    for fx_type in crate::native_menu::options::FX_BUS_SLOT_OPTIONS {
        let listens = realtime_engine::synth::fx_listens_to_source(fx_type);
        let params = serde_json::json!({});
        let items = super::super::fx_params::fx_param_items(fx_type, "fx", &params, Some(0));
        for (field, value) in [("source", "B2"), ("sourceTap", "post")] {
            let key = format!("fx.{field}");
            assert_eq!(
                items.iter().any(|item| item.key.as_ref() == Some(&key)),
                listens,
                "{key}"
            );
            assert_eq!(
                crate::is_valid_fx_string_param(fx_type, field, value),
                listens,
                "{fx_type} {field}"
            );
        }
    }
}
