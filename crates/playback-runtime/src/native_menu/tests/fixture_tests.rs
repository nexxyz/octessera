use super::*;
use crate::native_runner::ScanMode;
use crate::native_runner::{LaneKind, ModulationAxis};

#[test]
pub(crate) fn fx_bus_and_global_fx_option_sets_only_share_supported_processors() {
    let shared_fx = [
        "none",
        "vinyl",
        "eq",
        "compressor",
        "saturator",
        "distortion",
        "bitcrusher",
    ];
    for fx_type in FX_BUS_SLOT_OPTIONS {
        assert!(is_valid_fx_bus_slot_type(fx_type));
        if is_valid_global_fx_slot_type(fx_type) {
            assert!(
                shared_fx.contains(fx_type),
                "{fx_type} should not be global"
            );
        }
    }
    for fx_type in GLOBAL_FX_SLOT_OPTIONS {
        assert!(is_valid_global_fx_slot_type(fx_type));
        if is_valid_fx_bus_slot_type(fx_type) {
            assert!(
                shared_fx.contains(fx_type),
                "{fx_type} should not be a bus FX"
            );
        }
    }
}

#[test]
pub(crate) fn native_menu_snapshot_rows_fit_oled_width() {
    for mut menu in representative_help_menus() {
        for cursor in 0..menu.root.children.len() {
            menu.state.stack.clear();
            menu.state.cursor = cursor;
            for line in menu.snapshot().lines {
                assert!(line.chars().count() <= 20, "row too wide: {line:?}");
            }
        }
    }
}

#[test]
pub(crate) fn aux_mappings_include_plain_and_shifted_rows() {
    let root = NativeMenuModel::new(config()).root;

    let turn = find_item_by_key(&root, "aux:0:turn").unwrap();
    assert_eq!(turn.label, "Turn: (none)");

    let shift_turn = find_item_by_key(&root, "shiftAux:0:turn").unwrap();
    assert_eq!(shift_turn.label, "S+Turn: (none)");

    let click = find_item_by_key(&root, "aux1.click.none").unwrap();
    assert!(matches!(
        click.value,
        NativeMenuValue::Action(NativeMenuAction::SetClick {
            slot: ClickPickerSlot::Aux {
                index: 0,
                shifted: false
            },
            ..
        })
    ));

    let shift_click = find_item_by_key(&root, "shift_aux1.click.none").unwrap();
    assert!(matches!(
        shift_click.value,
        NativeMenuValue::Action(NativeMenuAction::SetClick {
            slot: ClickPickerSlot::Aux {
                index: 0,
                shifted: true
            },
            ..
        })
    ));
}

pub(crate) fn representative_help_menus() -> Vec<NativeMenuModel> {
    let mut board = config();
    board.board = true;
    let mut menus = vec![NativeMenuModel::new(config()), NativeMenuModel::new(board)];
    let midi_instrument = [instrument(InstrumentType::Midi)];
    for (raspberry, role) in [
        (false, crate::native_runner::UsbDataRole::Gadget),
        (true, crate::native_runner::UsbDataRole::Gadget),
        (true, crate::native_runner::UsbDataRole::Host),
    ] {
        let mut connected = config();
        connected.board = true;
        connected.usb_data_role_available = raspberry;
        connected.usb_data_role = role;
        connected.midi_to_computer = !raspberry;
        connected.instruments = &midi_instrument;
        menus.push(NativeMenuModel::new(connected));
    }

    let mut dynamic = config();
    dynamic.preset_names = vec!["One".into()];
    dynamic.preset_rename_source = Some("One".into());
    dynamic.midi_outputs = vec![("0".into(), "Out".into(), false)];
    dynamic.midi_inputs = vec![("0".into(), "In".into(), false)];
    dynamic.audio_out = vec![("Speakers".into(), "Speakers".into(), false)];
    dynamic.instrument_labels = vec!["I1: sampler".into()];
    let mut dynamic_instruments = [instrument(InstrumentType::Sampler)];
    dynamic_instruments[0].name = "sampler".into();
    dynamic.instruments = &dynamic_instruments;
    let browser = NativeSampleBrowser {
        instrument_slot: 0,
        sample_slot: 0,
        dir: String::new(),
        entries: Some(vec![
            SampleEntry {
                name: "Drums".into(),
                path: "Drums".into(),
                is_dir: true,
            },
            SampleEntry {
                name: "kick.wav".into(),
                path: "kick.wav".into(),
                is_dir: false,
            },
        ]),
    };
    dynamic.sample_browser = Some(&browser);
    let favourite_dirs = [String::new()];
    dynamic.sample_favourite_dirs = &favourite_dirs;
    let mut dynamic_menu = NativeMenuModel::new(dynamic);
    dynamic_menu.show_saved_copies(&[
        ("recovery".into(), "Recovery Copy".into()),
        ("bak-1".into(), "Bak 01-01 00:00".into()),
    ]);
    menus.push(dynamic_menu);

    let mut bluetooth = config();
    bluetooth.board = true;
    bluetooth.bluetooth_enabled = true;
    bluetooth.bluetooth_paired = vec![("AA:BB:CC:DD:EE:01".into(), "Keys".into())];
    bluetooth.bluetooth_found = vec![("AA:BB:CC:DD:EE:02".into(), "Speaker".into())];
    menus.push(NativeMenuModel::new(bluetooth));

    for tile_type in ["action", "param"] {
        let mut faders = config();
        faders.faders.tile_type = tile_type.into();
        menus.push(NativeMenuModel::new(faders));
    }

    let mut scanning_link = link_layer();
    scanning_link.scan_mode = ScanMode::Scanning;
    scanning_link
        .lane_mut(ModulationAxis::X, LaneKind::Velocity)
        .enabled = true;
    scanning_link
        .lane_mut(ModulationAxis::X, LaneKind::FilterCutoff)
        .enabled = true;
    scanning_link
        .lane_mut(ModulationAxis::X, LaneKind::FilterResonance)
        .enabled = true;
    scanning_link
        .lane_mut(ModulationAxis::Y, LaneKind::Velocity)
        .enabled = true;
    scanning_link
        .lane_mut(ModulationAxis::Y, LaneKind::FilterCutoff)
        .enabled = true;
    scanning_link
        .lane_mut(ModulationAxis::Y, LaneKind::FilterResonance)
        .enabled = true;
    let mut scanning = config();
    scanning.link_layers[0] = &scanning_link;
    menus.push(NativeMenuModel::new(scanning));

    for instrument_type in [
        "none",
        "synth",
        "sampler",
        "midi",
        "fm",
        "pluck",
        "drum",
        "midi_drum",
    ] {
        let mut instruments = [instrument(
            InstrumentType::from_wire_name(instrument_type).unwrap(),
        )];
        instruments[0].sample_velocity_levels_enabled = true;
        let mut cfg = config();
        cfg.instruments = &instruments;
        menus.push(NativeMenuModel::new(cfg));
    }

    for fx_type in FX_BUS_SLOT_OPTIONS {
        let mut fx_buses = config().fx_buses.to_vec();
        fx_buses[0].slots[0].fx_type = (*fx_type).into();
        fx_buses[0].slots[0].params = serde_json::json!({});
        let mut cfg = config();
        cfg.fx_buses = &fx_buses;
        menus.push(NativeMenuModel::new(cfg));
    }

    for fx_type in GLOBAL_FX_SLOT_OPTIONS {
        let mut global_fx = config().global_fx.to_vec();
        global_fx[0].fx_type = (*fx_type).into();
        global_fx[0].params = serde_json::json!({});
        let mut cfg = config();
        cfg.global_fx = &global_fx;
        menus.push(NativeMenuModel::new(cfg));
    }

    let mut stutter = config();
    stutter.play_fx_type = "stutter".into();
    stutter
        .play_fx_params
        .insert("rateHz".into(), serde_json::json!(8));
    menus.push(NativeMenuModel::new(stutter));

    for fx_type in crate::native_runner::play_fx::config::play_fx_types() {
        let mut cfg = config();
        cfg.play_fx_type = fx_type.into();
        menus.push(NativeMenuModel::new(cfg));
    }

    let mut hardware_rows = config();
    hardware_rows.board = true;
    hardware_rows.audio_optimization_capacity_available = true;
    hardware_rows.usb_data_role_available = true;
    hardware_rows.hdmi_mode = crate::NativeHdmiMode::CycleBehaviors;
    menus.push(NativeMenuModel::new(hardware_rows));

    let mut looping_sample_instruments = [instrument(InstrumentType::Sampler)];
    looping_sample_instruments[0].sample_playback[0].loop_mode = "forward";
    let mut looping_sample = config();
    looping_sample.instruments = &looping_sample_instruments;
    menus.push(NativeMenuModel::new(looping_sample));

    let mut third_slot_duck_fx_buses = config().fx_buses.to_vec();
    third_slot_duck_fx_buses[0].slots[2].fx_type = "duck".into();
    third_slot_duck_fx_buses[0].slots[2].params = serde_json::json!({});
    let mut third_slot_duck = config();
    third_slot_duck.fx_buses = &third_slot_duck_fx_buses;
    menus.push(NativeMenuModel::new(third_slot_duck));

    menus
}

pub(crate) fn contains_set_binding(item: &NativeMenuItem, target: &str, key: &str) -> bool {
    if let NativeMenuValue::Action(NativeMenuAction::SetParamBinding { target: t, binding }) =
        &item.value
    {
        if t == target && binding.key == key {
            return true;
        }
    }
    item.children
        .iter()
        .any(|child| contains_set_binding(child, target, key))
}

pub(crate) fn contains_aux_click_action(
    item: &NativeMenuItem,
    index: usize,
    action_key: &PlatformAction,
) -> bool {
    if let NativeMenuValue::Action(NativeMenuAction::SetClick {
        slot:
            ClickPickerSlot::Aux {
                index: action_index,
                shifted: false,
            },
        action: Some(action),
    }) = &item.value
    {
        if *action_index == index {
            if let NativeMenuAction::PlatformEffect(effect) = action.as_ref() {
                if effect == action_key {
                    return true;
                }
            }
        }
    }
    item.children
        .iter()
        .any(|child| contains_aux_click_action(child, index, action_key))
}

pub(crate) fn find_item_by_key<'a>(
    item: &'a NativeMenuItem,
    key: &str,
) -> Option<&'a NativeMenuItem> {
    if item.key.as_deref() == Some(key) {
        return Some(item);
    }
    item.children
        .iter()
        .find_map(|child| find_item_by_key(child, key))
}

pub(crate) fn find_path_by_key(item: &NativeMenuItem, key: &str) -> Option<Vec<usize>> {
    if item.key.as_deref() == Some(key) {
        return Some(vec![]);
    }
    item.children.iter().enumerate().find_map(|(index, child)| {
        find_path_by_key(child, key).map(|mut path| {
            path.insert(0, index);
            path
        })
    })
}

pub(crate) fn contains_aux_click_restart(item: &NativeMenuItem, index: usize) -> bool {
    if let NativeMenuValue::Action(NativeMenuAction::SetClick {
        slot:
            ClickPickerSlot::Aux {
                index: action_index,
                shifted: false,
            },
        action: Some(action),
    }) = &item.value
    {
        if *action_index == index
            && matches!(
                action.as_ref(),
                NativeMenuAction::RestartLayer { layer_index: 0 }
            )
        {
            return true;
        }
    }
    item.children
        .iter()
        .any(|child| contains_aux_click_restart(child, index))
}
