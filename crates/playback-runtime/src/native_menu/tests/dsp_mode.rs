use super::*;

#[test]
fn performance_mode_help_covers_both_values_on_pi() {
    let mut config = config();
    config.board = true;
    config.audio_optimization_capacity_available = true;
    let target = NativeMenuModel::new(config)
        .help_targets()
        .into_iter()
        .find(|target| target.key == "key:sound.optimizeFor")
        .expect("DSP mode help target");
    let entry = crate::native_help::resolve_native_help_entry(&target).expect("DSP mode help");
    let copy = format!("{} {}", entry.line1, entry.line2);
    assert_eq!(entry.title, "Perf. Mode");
    assert!(copy.contains("Latency"));
    assert!(copy.contains("Capacity"));
}

#[test]
fn board_device_help_targets_match_desktop_visibility_policy() {
    let desktop = NativeMenuModel::new(config());
    assert!(!desktop.help_targets().into_iter().any(|target| {
        target.key == "key:audioOutputs.dac"
            || target.key == "key:audioOutputs.usb"
            || target.key == "key:audioOutputs.hdmi"
            || target.key == "key:usb.midiOutEnabled"
            || target.key == "key:usb.dataRole"
            || target.key == "key:hdmi.mode"
    }));

    let mut pi_config = config();
    pi_config.board = true;
    pi_config.usb_data_role_available = true;
    let pi_targets = NativeMenuModel::new(pi_config);
    let usb_target = pi_targets
        .help_targets()
        .into_iter()
        .find(|target| target.key == "key:audioOutputs.usb")
        .expect("Pi USB Audio help target");
    assert_eq!(
        crate::native_help::resolve_native_help_entry(&usb_target)
            .expect("Pi USB Audio help entry")
            .title,
        "USB Audio"
    );
    let role_target = pi_targets
        .help_targets()
        .into_iter()
        .find(|target| target.key == "key:usb.dataRole")
        .expect("Raspberry USB To help target");
    let role_entry = crate::native_help::resolve_native_help_entry(&role_target)
        .expect("Raspberry USB To help entry");
    assert_eq!(role_entry.path, "System > Connections > USB To");
    assert_eq!(role_entry.title, "USB To");
    let role_copy = format!("{} {}", role_entry.line1, role_entry.line2).to_lowercase();
    for phrase in [
        "otg adapter",
        "stay off when you go back",
        "stop an sd2 transfer",
    ] {
        assert!(role_copy.contains(phrase), "USB To help omitted {phrase}");
    }
}

#[test]
fn connection_help_names_the_port_of_the_board_it_shows_on() {
    let config_for = |board, raspberry, role, midi_to_computer| {
        let mut config = config();
        config.board = board;
        config.usb_data_role_available = raspberry;
        config.usb_data_role = role;
        config.midi_to_computer = midi_to_computer;
        config
    };
    let help = |config: &NativeMenuConfig, label: &str| {
        let target = NativeMenuModel::new(config.clone())
            .help_targets()
            .into_iter()
            .find(|target| target.path.ends_with(&format!(" > {label}")))
            .unwrap_or_else(|| panic!("{label} is not shown"));
        let entry = crate::native_help::resolve_native_help_entry(&target).expect(label);
        format!("{} {}", entry.line1, entry.line2)
    };
    let gadget = crate::native_runner::UsbDataRole::Gadget;
    let host = crate::native_runner::UsbDataRole::Host;
    let midi_slot = [instrument(crate::native_runner::InstrumentType::Midi)];
    let desktop = config_for(false, false, gadget, false);
    let mut orange = config_for(true, false, gadget, false);
    orange.instruments = &midi_slot;
    let mut raspberry = config_for(true, true, gadget, false);
    raspberry.instruments = &midi_slot;
    let raspberry_gear = config_for(true, true, host, false);
    for (config, label, phrases) in [
        (
            &orange,
            "MIDI To",
            vec![
                "right USB port",
                "two dots",
                "left USB port",
                "one dot",
                "no Octessera MIDI device",
            ],
        ),
        (
            &orange,
            "MIDI Gear",
            vec!["left USB port", "one dot", "USB hub"],
        ),
        (&orange, "USB Audio", vec!["right USB port", "two dots"]),
        (
            &orange,
            "SD Card 2",
            vec!["right USB port", "MIDI To: MIDI Gear"],
        ),
        (
            &orange,
            "Start Transfer",
            vec!["right USB port", "MIDI To: MIDI Gear"],
        ),
        (
            &orange,
            "MIDI",
            vec!["MIDI To picks your computer or your MIDI gear"],
        ),
        (
            &orange,
            "MIDI Active",
            vec!["MIDI To, further down this page"],
        ),
        (
            &orange,
            "MIDI Inst. > Enabled",
            vec!["MIDI To at Computer", "at MIDI Gear"],
        ),
        (&raspberry, "MIDI", vec!["USB To picks"]),
        (&raspberry, "MIDI Active", vec!["USB To picks"]),
        (&raspberry, "MIDI Inst. > Enabled", vec!["USB To: USB Gear"]),
        (
            &raspberry,
            "MIDI To",
            vec!["side nearest you", "Off: no MIDI over USB", "USB To"],
        ),
        (&raspberry, "USB Audio", vec!["side nearest you"]),
        (
            &raspberry,
            "SD Card 2",
            vec!["side nearest you", "MIDI To: Off"],
        ),
        (
            &raspberry,
            "Start Transfer",
            vec!["side nearest you", "MIDI To: Off"],
        ),
        (&raspberry_gear, "MIDI Gear", vec!["OTG adapter", "USB hub"]),
        (
            &desktop,
            "MIDI Gear",
            vec!["MIDI Out: the gear", "MIDI In: the gear"],
        ),
    ] {
        let text = help(config, label);
        for phrase in phrases {
            assert!(text.contains(phrase), "{label} help omits {phrase}: {text}");
        }
    }
    for config in [&desktop, &orange] {
        for label in ["MIDI", "MIDI Active", "MIDI Gear"] {
            assert!(!help(config, label).contains("USB To"), "{label}");
        }
    }
    for label in ["MIDI", "MIDI Active", "MIDI Gear"] {
        assert!(!help(&desktop, label).contains("port"), "{label}");
    }
}
